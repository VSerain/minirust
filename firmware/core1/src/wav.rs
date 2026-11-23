//! WAV PCM, 16 ou 24 bits, mono ou stéréo : le plus simple des formats, pour prouver la chaîne
//! entre les deux cœurs. Le son sort comme celui des décodeurs d'origine : 16 bits en un mot
//! par trame (gauche dans les 16 bits du bas), 24 bits sur trois octets, gauche puis droite.
use crate::{file, Result};

/// Trames rendues par décodage, comme un bloc MP3 : le cœur 0 garde la place pour 2048.
const FRAMES: usize = 1152;
const MAX_CHANNELS: usize = 2;
const MAX_BYTES_PER_SAMPLE: usize = 3;
const RAW_BYTES: usize = FRAMES * MAX_CHANNELS * MAX_BYTES_PER_SAMPLE;
const FORMAT_PCM: u16 = 1;
const FORMAT_EXTENSIBLE: u16 = 0xFFFE;
const MS_PER_SECOND: u64 = 1000;

static mut RAW: [u8; RAW_BYTES] = [0; RAW_BYTES];
/// Son rendu : 16 bits en mots, ou 24 bits sur 6 octets par trame (même place au plus).
static mut OUT: [u32; FRAMES * 2] = [0; FRAMES * 2];

pub struct Wav {
    hertz: u32,
    channels: usize,
    bytes_per_sample: usize,
    /// Début des échantillons dans le fichier, et leur taille.
    data_start: u32,
    data_bytes: u32,
    /// Trames déjà rendues.
    frame: u32,
}

fn le16(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}

fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// Saute `count` octets en les lisant (le fichier n'a qu'un curseur, qui avance tout seul).
fn skip(mut count: u32) -> bool {
    let mut scratch = [0u8; 64];
    while count > 0 {
        let take = (count as usize).min(scratch.len());
        if file::read_all(&mut scratch[..take]) < take {
            return false;
        }
        count -= take as u32;
    }
    true
}

impl Wav {
    /// Lit l'en-tête (RIFF, `fmt `, puis jusqu'à `data`) et remplit la fiche de résultat.
    pub fn open(size: u32, result: &mut Result) -> Option<Wav> {
        let mut header = [0u8; 12];
        if file::read_all(&mut header) < 12 || &header[..4] != b"RIFF" || &header[8..] != b"WAVE" {
            return None;
        }
        let mut position = 12u32;
        let mut format = None;
        loop {
            let mut chunk = [0u8; 8];
            if file::read_all(&mut chunk) < 8 {
                return None;
            }
            position += 8;
            let length = le32(&chunk[4..]);
            match &chunk[..4] {
                b"fmt " => {
                    let mut fmt = [0u8; 16];
                    if length < 16 || file::read_all(&mut fmt) < 16 {
                        return None;
                    }
                    format = Some((le16(&fmt), le16(&fmt[2..]) as usize, le32(&fmt[4..]), le16(&fmt[14..]) as usize));
                    // Le reste (extension), et l'octet de bourrage d'un morceau impair.
                    if !skip(length - 16 + (length & 1)) {
                        return None;
                    }
                    position += length + (length & 1);
                }
                b"data" => {
                    let (tag, channels, hertz, bits) = format?;
                    let supported = matches!(tag, FORMAT_PCM | FORMAT_EXTENSIBLE) && (1..=MAX_CHANNELS).contains(&channels) && matches!(bits, 16 | 24);
                    if !supported || hertz == 0 {
                        return None;
                    }
                    let bytes_per_sample = bits / 8;
                    let block = (channels * bytes_per_sample) as u32;
                    // Taille annoncée parfois fausse (enregistrement coupé) : bornée au fichier.
                    let data_bytes = length.min(size.saturating_sub(position)) / block * block;
                    let wav = Wav { hertz, channels, bytes_per_sample, data_start: position, data_bytes, frame: 0 };
                    result.hertz = hertz;
                    result.bits = bits as u32;
                    result.bitrate = hertz * block * 8;
                    result.duration_ms = (wav.total_frames() as u64 * MS_PER_SECOND / hertz as u64) as u32;
                    result.position_ms = 0;
                    result.frames = 0;
                    return Some(wav);
                }
                _ => {
                    if !skip(length + (length & 1)) {
                        return None;
                    }
                    position += length + (length & 1);
                }
            }
        }
    }

    fn block(&self) -> usize {
        self.channels * self.bytes_per_sample
    }

    fn total_frames(&self) -> u32 {
        self.data_bytes / self.block() as u32
    }

    /// Rend le bloc suivant dans la fiche ; faux à la fin du morceau.
    pub fn decode(&mut self, result: &mut Result) -> bool {
        let left = self.total_frames() - self.frame;
        let frames = (left as usize).min(FRAMES);
        if frames == 0 {
            return false;
        }
        let raw = unsafe { &mut *core::ptr::addr_of_mut!(RAW) };
        let out = unsafe { &mut *core::ptr::addr_of_mut!(OUT) };
        let block = self.block();
        let got = file::read_all(&mut raw[..frames * block]) / block;
        if got == 0 {
            return false;
        }
        let stereo = self.channels == 2;
        if self.bytes_per_sample == 2 {
            for (word, f) in out.iter_mut().zip(raw.chunks_exact(block)).take(got) {
                let left = le16(f) as u32;
                let right = if stereo { le16(&f[2..]) as u32 } else { left };
                *word = left | right << 16;
            }
        } else {
            let bytes = unsafe { core::slice::from_raw_parts_mut(out.as_mut_ptr() as *mut u8, got * 6) };
            for (o, f) in bytes.chunks_exact_mut(6).zip(raw.chunks_exact(block)).take(got) {
                o[..3].copy_from_slice(&f[..3]);
                o[3..].copy_from_slice(if stereo { &f[3..6] } else { &f[..3] });
            }
        }
        result.position_ms = (self.frame as u64 * MS_PER_SECOND / self.hertz as u64) as u32;
        self.frame += got as u32;
        result.samples = out.as_ptr() as u32;
        result.frames = got as u32;
        true
    }

    /// Se place à `position_ms`.
    pub fn seek(&mut self, position_ms: u32, result: &mut Result) {
        let frame = (position_ms as u64 * self.hertz as u64 / MS_PER_SECOND) as u32;
        self.frame = frame.min(self.total_frames());
        file::seek(self.data_start + self.frame * self.block() as u32);
        result.position_ms = position_ms;
    }
}
