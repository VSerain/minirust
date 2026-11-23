//! MP3 (MPEG 1, 2 et 2.5, couche III) par le décodeur libre Helix (RealNetworks, C en virgule
//! fixe, `helix/`) : le Cortex-M3 n'a pas de FPU, un décodeur en flottants serait trop lent.
//!
//! Ce module s'occupe de tout ce qui entoure les trames : étiquette ID3v2 à sauter, en-tête
//! Xing/Info ou VBRI (nombre de trames, table de saut), durée, débit, sauts dans le morceau.
//! Le son sort comme celui du décodeur d'origine : 16 bits, un mot par trame stéréo (gauche
//! dans les 16 bits du bas), le mono recopié des deux côtés.
use crate::{file, Result};
use core::ffi::c_void;

#[repr(C)]
#[derive(Default)]
struct FrameInfo {
    bitrate: i32,
    channels: i32,
    hertz: i32,
    bits: i32,
    samples: i32,
    layer: i32,
    version: i32,
}

extern "C" {
    fn MP3InitDecoder() -> *mut c_void;
    fn MP3FindSyncWord(buffer: *const u8, bytes: i32) -> i32;
    fn MP3Decode(decoder: *mut c_void, input: *mut *mut u8, left: *mut i32, output: *mut i16, use_size: i32) -> i32;
    fn MP3GetLastFrameInfo(decoder: *mut c_void, info: *mut FrameInfo);
    fn EchoMP3Reset(decoder: *mut c_void);
}

const ERR_INDATA_UNDERFLOW: i32 = -1;
const ERR_MAINDATA_UNDERFLOW: i32 = -2;

/// Tampon d'entrée : deux trames au moins (une trame fait au plus 1441 octets).
const INPUT_BYTES: usize = 4096;
/// En dessous, on remplit avant de décoder : une trame entière doit tenir.
const REFILL_BELOW: usize = 2048;
const MAX_FRAMES_OUT: usize = 1152;
const MS_PER_SECOND: u64 = 1000;
/// Recherche du premier en-tête valide, au plus loin (fichiers avec données en tête).
const SYNC_SEARCH_BYTES: u32 = 256 * 1024;
const ID3_HEADER: usize = 10;
const ID3_FOOTER_FLAG: u8 = 0x10;
const TOC_ENTRIES: usize = 100;

static mut INPUT: [u8; INPUT_BYTES] = [0; INPUT_BYTES];
static mut PCM: [i16; MAX_FRAMES_OUT * 2] = [0; MAX_FRAMES_OUT * 2];
static mut OUT: [u32; MAX_FRAMES_OUT] = [0; MAX_FRAMES_OUT];
/// Le décodeur Helix, créé une fois par chargement du programme.
static mut DECODER: *mut c_void = core::ptr::null_mut();

fn decoder() -> *mut c_void {
    unsafe {
        if DECODER.is_null() {
            DECODER = MP3InitDecoder();
        }
        DECODER
    }
}

fn input() -> &'static mut [u8; INPUT_BYTES] {
    unsafe { &mut *core::ptr::addr_of_mut!(INPUT) }
}

/// En-tête de trame (4 octets), ce qu'il faut pour se repérer sans décoder.
#[derive(Clone, Copy)]
struct Header {
    mpeg1: bool,
    mono: bool,
    hertz: u32,
    /// Débit en bit/s.
    bitrate: u32,
    length: u32,
}

impl Header {
    fn parse(b: &[u8]) -> Option<Header> {
        const MPEG1_KBPS: [u32; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
        const MPEG2_KBPS: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
        const MPEG1_HERTZ: [u32; 3] = [44100, 48000, 32000];
        if b.len() < 4 || b[0] != 0xFF || b[1] & 0xE0 != 0xE0 {
            return None;
        }
        let version = (b[1] >> 3) & 3; // 3 : MPEG 1, 2 : MPEG 2, 0 : MPEG 2.5
        let layer = (b[1] >> 1) & 3; // 1 : couche III
        let rate = (b[2] >> 4) as usize;
        let frequency = ((b[2] >> 2) & 3) as usize;
        if version == 1 || layer != 1 || rate == 0 || rate == 15 || frequency == 3 {
            return None;
        }
        let mpeg1 = version == 3;
        let hertz = MPEG1_HERTZ[frequency] >> if mpeg1 { 0 } else if version == 2 { 1 } else { 2 };
        let bitrate = if mpeg1 { MPEG1_KBPS[rate] } else { MPEG2_KBPS[rate] } * 1000;
        let padding = ((b[2] >> 1) & 1) as u32;
        let length = if mpeg1 { 144 } else { 72 } * bitrate / hertz + padding;
        Some(Header { mpeg1, mono: b[3] >> 6 == 3, hertz, bitrate, length })
    }

    fn samples(&self) -> u32 {
        if self.mpeg1 { 1152 } else { 576 }
    }

    /// Place de l'en-tête Xing/Info dans la trame : après les informations annexes.
    fn xing_offset(&self) -> usize {
        4 + match (self.mpeg1, self.mono) {
            (true, false) => 32,
            (true, true) | (false, false) => 17,
            (false, true) => 9,
        }
    }
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

pub struct Mp3 {
    /// Octets valides du tampon : `INPUT[start..start + len]`.
    start: usize,
    len: usize,
    end_of_file: bool,
    hertz: u32,
    /// Début et taille du son dans le fichier (étiquette et trame Xing exclues).
    audio_start: u32,
    audio_bytes: u32,
    duration_ms: u32,
    /// Table de saut Xing : position en 256es du fichier, pour chaque pour-cent de la durée.
    toc: Option<[u8; TOC_ENTRIES]>,
    /// Débit moyen connu par l'en-tête Xing/VBRI (débit variable), sinon 0.
    average_bitrate: u32,
    /// Position du dernier saut, et trames rendues depuis.
    base_ms: u32,
    frames_done: u64,
}

impl Mp3 {
    pub fn open(size: u32, result: &mut Result) -> Option<Mp3> {
        if decoder().is_null() {
            return None;
        }
        let mut mp3 = Mp3 { start: 0, len: 0, end_of_file: false, hertz: 0, audio_start: 0, audio_bytes: 0, duration_ms: 0, toc: None, average_bitrate: 0, base_ms: 0, frames_done: 0 };
        // Étiquette ID3v2 : sautée d'un coup, elle peut peser des Mo (pochette).
        file::seek(0);
        let mut position = 0u32;
        loop {
            let mut tag = [0u8; ID3_HEADER];
            if file::read_all(&mut tag) < ID3_HEADER || &tag[..3] != b"ID3" {
                break;
            }
            let body = tag[6..10].iter().fold(0u32, |size, &b| size << 7 | (b & 0x7F) as u32);
            let footer = if tag[5] & ID3_FOOTER_FLAG != 0 { ID3_HEADER as u32 } else { 0 };
            position += ID3_HEADER as u32 + body + footer;
            file::seek(position);
        }
        file::seek(position);
        mp3.reset_input();
        // Premier en-tête suivi d'un second à la bonne distance : pas un faux synchronisme.
        let mut offset = position;
        let header = loop {
            mp3.fill();
            if offset - position > SYNC_SEARCH_BYTES || mp3.len < 4 {
                return None;
            }
            let found = unsafe { MP3FindSyncWord(input().as_ptr().add(mp3.start), mp3.len as i32) };
            if found < 0 {
                let drop = mp3.len.saturating_sub(3);
                mp3.consume(drop);
                offset += drop as u32;
                continue;
            }
            mp3.consume(found as usize);
            offset += found as u32;
            let bytes = &input()[mp3.start..mp3.start + mp3.len];
            match Header::parse(bytes) {
                Some(h) => match bytes.get(h.length as usize..) {
                    Some(next) if next.len() >= 4 => {
                        if Header::parse(next).is_some_and(|next| next.hertz == h.hertz) {
                            break h;
                        }
                        mp3.consume(1);
                        offset += 1;
                    }
                    // Une seule trame avant la fin du fichier : on la croit.
                    _ => break h,
                },
                None => {
                    mp3.consume(1);
                    offset += 1;
                }
            }
        };
        mp3.hertz = header.hertz;
        mp3.audio_start = offset;
        mp3.audio_bytes = size.saturating_sub(offset);
        let mut frames = None;
        // En-tête Xing/Info (LAME…) ou VBRI (Fraunhofer) dans la première trame.
        let frame = &input()[mp3.start..mp3.start + (header.length as usize).min(mp3.len)];
        let xing = header.xing_offset();
        if frame.len() >= xing + 8 && (&frame[xing..xing + 4] == b"Xing" || &frame[xing..xing + 4] == b"Info") {
            let flags = be32(&frame[xing + 4..]);
            let mut at = xing + 8;
            if flags & 1 != 0 && frame.len() >= at + 4 {
                frames = Some(be32(&frame[at..]));
                at += 4;
            }
            if flags & 2 != 0 && frame.len() >= at + 4 {
                let bytes = be32(&frame[at..]);
                if bytes > header.length && bytes <= mp3.audio_bytes {
                    mp3.audio_bytes = bytes;
                }
                at += 4;
            }
            if flags & 4 != 0 && frame.len() >= at + TOC_ENTRIES {
                let mut toc = [0u8; TOC_ENTRIES];
                toc.copy_from_slice(&frame[at..at + TOC_ENTRIES]);
                mp3.toc = Some(toc);
            }
        } else if frame.len() >= 36 + 18 && &frame[36..40] == b"VBRI" {
            mp3.audio_bytes = be32(&frame[46..]).min(mp3.audio_bytes);
            frames = Some(be32(&frame[50..]));
        }
        // La trame Xing/VBRI ne contient pas de son : on la passe.
        if frames.is_some() {
            mp3.consume((header.length as usize).min(mp3.len));
            mp3.audio_start += header.length;
            mp3.audio_bytes = mp3.audio_bytes.saturating_sub(header.length);
        }
        mp3.duration_ms = match frames {
            Some(count) if count > 0 => (count as u64 * header.samples() as u64 * MS_PER_SECOND / header.hertz as u64) as u32,
            _ => (mp3.audio_bytes as u64 * 8 * MS_PER_SECOND / header.bitrate as u64) as u32,
        };
        if frames.is_some() && mp3.duration_ms > 0 {
            mp3.average_bitrate = (mp3.audio_bytes as u64 * 8 * MS_PER_SECOND / mp3.duration_ms as u64) as u32;
        }
        result.hertz = header.hertz;
        result.bits = 16;
        result.bitrate = if mp3.average_bitrate != 0 { mp3.average_bitrate } else { header.bitrate };
        result.duration_ms = mp3.duration_ms;
        result.position_ms = 0;
        result.frames = 0;
        Some(mp3)
    }

    fn reset_input(&mut self) {
        self.start = 0;
        self.len = 0;
        self.end_of_file = false;
    }

    fn consume(&mut self, count: usize) {
        let count = count.min(self.len);
        self.start += count;
        self.len -= count;
    }

    /// Ramène le reste en tête du tampon et le complète depuis le fichier.
    fn fill(&mut self) {
        let buffer = input();
        if self.start > 0 {
            buffer.copy_within(self.start..self.start + self.len, 0);
            self.start = 0;
        }
        while !self.end_of_file && self.len < INPUT_BYTES {
            let count = file::read(&mut buffer[self.len..]);
            if count == 0 {
                self.end_of_file = true;
            }
            self.len += count;
        }
    }

    /// Rend la trame suivante dans la fiche ; faux à la fin du morceau.
    pub fn decode(&mut self, result: &mut Result) -> bool {
        let decoder = decoder();
        loop {
            if self.len < REFILL_BELOW && !self.end_of_file {
                self.fill();
            }
            if self.len == 0 {
                return false;
            }
            let found = unsafe { MP3FindSyncWord(input().as_ptr().add(self.start), self.len as i32) };
            if found < 0 {
                if self.end_of_file {
                    return false;
                }
                self.consume(self.len.saturating_sub(3));
                continue;
            }
            self.consume(found as usize);
            let mut at = unsafe { input().as_mut_ptr().add(self.start) };
            let mut left = self.len as i32;
            let error = unsafe { MP3Decode(decoder, &mut at, &mut left, core::ptr::addr_of_mut!(PCM).cast(), 0) };
            let used = self.len - left.max(0) as usize;
            match error {
                0 => {
                    self.consume(used);
                    let mut info = FrameInfo::default();
                    unsafe { MP3GetLastFrameInfo(decoder, &mut info) };
                    let channels = info.channels.max(1) as usize;
                    let frames = (info.samples.max(0) as usize / channels).min(MAX_FRAMES_OUT);
                    let pcm = unsafe { &*core::ptr::addr_of!(PCM) };
                    let out = unsafe { &mut *core::ptr::addr_of_mut!(OUT) };
                    if channels == 2 {
                        for (word, pair) in out.iter_mut().zip(pcm.chunks_exact(2)).take(frames) {
                            *word = pair[0] as u16 as u32 | (pair[1] as u16 as u32) << 16;
                        }
                    } else {
                        for (word, &sample) in out.iter_mut().zip(pcm.iter()).take(frames) {
                            *word = sample as u16 as u32 * 0x1_0001;
                        }
                    }
                    result.position_ms = self.base_ms + (self.frames_done * MS_PER_SECOND / self.hertz as u64) as u32;
                    self.frames_done += frames as u64;
                    if self.average_bitrate == 0 && info.bitrate > 0 {
                        result.bitrate = info.bitrate as u32;
                    }
                    result.samples = out.as_ptr() as u32;
                    result.frames = frames as u32;
                    return true;
                }
                // Trame incomplète : il faut plus d'octets, ou c'est la fin du fichier.
                ERR_INDATA_UNDERFLOW => {
                    if self.end_of_file {
                        return false;
                    }
                    self.fill();
                }
                // Après un saut, le réservoir de bits n'a pas encore ses trames d'avant : la
                // trame est sautée, sans son, comme le font tous les décodeurs.
                ERR_MAINDATA_UNDERFLOW => self.consume(used),
                // Trame abîmée : on cherche la suivante.
                _ => self.consume(used.max(1)),
            }
        }
    }

    /// Se place à `position_ms` : par la table Xing si elle existe, sinon en proportion.
    pub fn seek(&mut self, position_ms: u32, result: &mut Result) {
        let position_ms = position_ms.min(self.duration_ms);
        let duration = self.duration_ms.max(1) as u64;
        let byte = match &self.toc {
            Some(toc) => {
                // Position en 256es de pour-cent, puis interpolation entre deux entrées.
                let scaled = position_ms as u64 * TOC_ENTRIES as u64 * 256 / duration;
                let percent = (scaled / 256).min(TOC_ENTRIES as u64 - 1) as usize;
                let fraction = scaled % 256;
                let low = toc[percent] as u64;
                let high = if percent + 1 < TOC_ENTRIES { toc[percent + 1] as u64 } else { 256 };
                let at = low * 256 + high.saturating_sub(low) * fraction;
                self.audio_bytes as u64 * at / 65536
            }
            None => self.audio_bytes as u64 * position_ms as u64 / duration,
        };
        let position = self.audio_start + byte as u32;
        file::seek(position);
        self.reset_input();
        unsafe { EchoMP3Reset(decoder()) };
        self.base_ms = position_ms;
        self.frames_done = 0;
        result.position_ms = position_ms;
    }
}
