//! FLAC par notre décodeur en Rust (`firmware/decoders`, comparé au bit près à ffmpeg).
//!
//! Le bloc d'échantillons (36 Ko pour 4608 échantillons stéréo) est pris dans la réserve du
//! C (`alloc`) : le programme est rechargé à chaque morceau, et un morceau FLAC n'y crée
//! jamais le décodeur MP3. Les trames FLAC (souvent 4096 ou 4608 échantillons) sont rendues
//! par tranches de 1152 au plus, la place que le cœur 0 garde dans l'anneau.
//!
//! Le son sort comme celui des autres décodeurs : 16 bits en un mot par trame (gauche dans les
//! 16 bits du bas), 24 bits sur trois octets, gauche puis droite. Les profondeurs
//! intermédiaires (8, 12, 20 bits) sont ramenées à 16 ou 24 bits, le mono recopié des deux
//! côtés.
use crate::{alloc, file, Result};
use minirust_decoders::flac::{Decoder, StreamInfo, SUBSET_MAX_BLOCK};
use minirust_decoders::ByteSource;

type Block = [[i32; SUBSET_MAX_BLOCK]; 2];

/// Trames rendues par décodage, comme un bloc MP3.
const FRAMES: usize = 1152;
/// Octets lus d'un coup dans le tampon du fichier.
const INPUT_BYTES: usize = 2048;
const MS_PER_SECOND: u64 = 1000;
const BYTES_24_BITS: usize = 6;
/// Saut : on vise un peu avant le point voulu, d'environ une trame compressée, pour tomber
/// sur la trame qui le contient (une trame se cherche vers l'avant).
const SEEK_MARGIN_BYTES: u32 = 16 * 1024;
/// Saut : au-delà de cet écart (en secondes de son), on recalcule la position plutôt que de
/// décoder jusqu'au point voulu.
const SEEK_CLOSE_SECONDS: u64 = 1;
const SEEK_ATTEMPTS: usize = 8;

static mut INPUT: [u8; INPUT_BYTES] = [0; INPUT_BYTES];
/// Son rendu : 16 bits en mots, ou 24 bits sur 6 octets par trame.
static mut OUT: [u32; FRAMES * BYTES_24_BITS / 4] = [0; FRAMES * BYTES_24_BITS / 4];

/// Octets du fichier pour le décodeur, par le tampon que remplit le cœur 0.
pub struct Source {
    start: usize,
    len: usize,
    /// Position dans le fichier de la fin des octets déjà lus.
    fetched: u32,
}

impl Source {
    /// Position dans le fichier du prochain octet à rendre.
    fn position(&self) -> u32 {
        self.fetched - (self.len - self.start) as u32
    }

    fn move_to(&mut self, position: u32) {
        file::seek(position);
        (self.start, self.len, self.fetched) = (0, 0, position);
    }
}

impl ByteSource for Source {
    fn next_byte(&mut self) -> Option<u8> {
        let input = unsafe { &mut *core::ptr::addr_of_mut!(INPUT) };
        if self.start == self.len {
            self.len = file::read(input);
            self.start = 0;
            self.fetched += self.len as u32;
            if self.len == 0 {
                return None;
            }
        }
        let byte = input[self.start];
        self.start += 1;
        Some(byte)
    }
}

pub struct Flac {
    decoder: Decoder<Source>,
    info: StreamInfo,
    block: &'static mut Block,
    /// Échantillons de la trame en cours, et combien sont déjà rendus.
    count: usize,
    given: usize,
    /// Place du premier échantillon de la trame en cours dans le morceau.
    block_first: u64,
    /// Début des trames dans le fichier, et leur taille.
    audio_start: u32,
    audio_bytes: u32,
    /// 16 ou 24 : profondeur rendue au cœur 0.
    out_bits: u32,
}

impl Flac {
    pub fn open(size: u32, result: &mut Result) -> Option<Flac> {
        let mut decoder = Decoder::open(Source { start: 0, len: 0, fetched: 0 }).ok()?;
        let info = decoder.info();
        if !(1..=2).contains(&info.channels) || !(8..=24).contains(&info.bits) || info.hertz == 0 {
            return None;
        }
        let memory = alloc::malloc(core::mem::size_of::<Block>());
        if memory.is_null() {
            return None;
        }
        // La réserve est à zéro (RAM effacée au chargement) et alignée sur 8 octets.
        let block = unsafe { &mut *(memory as *mut Block) };
        let audio_start = decoder.source().position() - decoder.buffered_bytes();
        let audio_bytes = size.saturating_sub(audio_start);
        let out_bits = if info.bits <= 16 { 16 } else { 24 };
        let duration_ms = (info.total_frames * MS_PER_SECOND / info.hertz as u64) as u32;
        result.hertz = info.hertz;
        result.bits = out_bits;
        result.duration_ms = duration_ms;
        result.bitrate = if duration_ms == 0 { 0 } else { (audio_bytes as u64 * 8 * MS_PER_SECOND / duration_ms as u64) as u32 };
        result.position_ms = 0;
        result.frames = 0;
        Some(Flac { decoder, info, block, count: 0, given: 0, block_first: 0, audio_start, audio_bytes, out_bits })
    }

    /// Décode la trame suivante ; faux à la fin du morceau (ou sur une trame illisible).
    fn next_frame(&mut self) -> bool {
        match self.decoder.next_block(self.block) {
            Ok(frame) => {
                (self.count, self.given, self.block_first) = (frame.count, 0, frame.first);
                true
            }
            Err(_) => {
                (self.count, self.given) = (0, 0);
                false
            }
        }
    }

    /// Rend la tranche suivante dans la fiche ; faux à la fin du morceau.
    pub fn decode(&mut self, result: &mut Result) -> bool {
        if self.given == self.count && !self.next_frame() {
            return false;
        }
        let frames = (self.count - self.given).min(FRAMES);
        let range = self.given..self.given + frames;
        let left = &self.block[0][range.clone()];
        let right = &self.block[if self.info.channels == 2 { 1 } else { 0 }][range];
        let out = unsafe { &mut *core::ptr::addr_of_mut!(OUT) };
        let shift = self.out_bits - self.info.bits;
        if self.out_bits == 16 {
            for (word, (&l, &r)) in out.iter_mut().zip(left.iter().zip(right)) {
                *word = ((l << shift) as u16 as u32) | ((r << shift) as u16 as u32) << 16;
            }
        } else {
            let bytes = unsafe { core::slice::from_raw_parts_mut(out.as_mut_ptr() as *mut u8, frames * BYTES_24_BITS) };
            for (o, (&l, &r)) in bytes.chunks_exact_mut(BYTES_24_BITS).zip(left.iter().zip(right)) {
                o[..3].copy_from_slice(&((l << shift) as u32).to_le_bytes()[..3]);
                o[3..].copy_from_slice(&((r << shift) as u32).to_le_bytes()[..3]);
            }
        }
        result.position_ms = ((self.block_first + self.given as u64) * MS_PER_SECOND / self.info.hertz as u64) as u32;
        self.given += frames;
        result.samples = out.as_ptr() as u32;
        result.frames = frames as u32;
        true
    }

    /// Reprend la lecture du fichier à `position` octets : la trame suivante est cherchée
    /// par sa marque de début, puis décodée.
    fn frame_after(&mut self, position: u32) -> bool {
        self.decoder.source().move_to(position);
        self.decoder.discard();
        self.next_frame()
    }

    /// Position estimée dans le fichier de l'échantillon `sample`.
    fn estimate(&self, sample: u64) -> u32 {
        self.audio_start + (sample * self.audio_bytes as u64 / self.info.total_frames.max(1)) as u32
    }

    /// Se place à `position_ms`, à l'échantillon près : on vise par la taille du fichier, on
    /// corrige d'après le numéro de la trame trouvée, puis on décode jusqu'au point voulu.
    pub fn seek(&mut self, position_ms: u32, result: &mut Result) {
        result.position_ms = position_ms;
        let total = self.info.total_frames;
        let mut target = position_ms as u64 * self.info.hertz as u64 / MS_PER_SECOND;
        if total != 0 {
            target = target.min(total - 1);
        }
        let close = SEEK_CLOSE_SECONDS * self.info.hertz as u64;
        let mut at = if total == 0 { self.audio_start } else { self.estimate(target).saturating_sub(SEEK_MARGIN_BYTES).max(self.audio_start) };
        let mut found = false;
        for _ in 0..SEEK_ATTEMPTS {
            if !self.frame_after(at) {
                break;
            }
            let first = self.block_first;
            if first > target && at > self.audio_start {
                // Trop loin : on recule de l'écart, et d'une marge.
                let back = self.estimate(first - target) - self.audio_start + SEEK_MARGIN_BYTES;
                at = at.saturating_sub(back).max(self.audio_start);
            } else if first <= target && target - first > close && total != 0 {
                // Trop tôt, et loin : on avance d'autant.
                let ahead = self.estimate(target - first) - self.audio_start;
                at = (at + ahead).saturating_sub(SEEK_MARGIN_BYTES).max(at + 1);
            } else {
                found = true;
                break;
            }
        }
        if !found && !self.frame_after(self.audio_start) {
            return;
        }
        // Puis trame par trame jusqu'à celle qui contient le point voulu.
        while self.count != 0 && self.block_first + (self.count as u64) <= target {
            if !self.next_frame() {
                return;
            }
        }
        if self.count != 0 && self.block_first <= target {
            self.given = (target - self.block_first) as usize;
        }
    }
}
