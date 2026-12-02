//! Source WAV : le son est déjà prêt, il suffit de le lire. Pas besoin du cœur 1.
use super::sink::Sink;
use super::wav;
use crate::engine::storage::fat::Volume;
use crate::engine::storage::file::File;
use minirust_sdk::mmc::SECTOR;

const CURSOR: usize = 0;
const BYTES_PER_SAMPLE: usize = 2;
const BYTES_PER_FRAME: u32 = 4;
const MILLISECONDS: u64 = 1000;

pub struct WavSource {
    file: File,
    /// Début et taille des échantillons.
    data_offset: u32,
    data_size: u32,
    /// Octets d'échantillons pas encore lus.
    remaining: u32,
    hertz: u32,
    duration_ms: u32,
}

impl WavSource {
    pub fn open(mut file: File, volume: &mut Volume) -> Option<WavSource> {
        let mut head = [0u8; SECTOR];
        let count = file.read_all(CURSOR, volume, &mut head);
        let format = wav::parse(&head[..count])?;
        file.seek(CURSOR, format.data_offset as u32);
        let frames = format.data_size / BYTES_PER_FRAME;
        let duration_ms = (frames as u64 * MILLISECONDS / format.hertz as u64) as u32;
        Some(WavSource {
            file,
            data_offset: format.data_offset as u32,
            data_size: format.data_size,
            remaining: format.data_size,
            hertz: format.hertz,
            duration_ms,
        })
    }

    /// Saute à `position_ms`.
    pub fn seek(&mut self, position_ms: u32) {
        let frames = position_ms as u64 * self.hertz as u64 / MILLISECONDS;
        let done = (frames as u32 * BYTES_PER_FRAME).min(self.data_size);
        self.file.seek(CURSOR, self.data_offset + done);
        self.remaining = self.data_size - done;
    }

    /// Lit jusqu'à un secteur vers l'anneau.
    pub fn pump(&mut self, volume: &mut Volume, sink: &mut Sink) {
        if sink.free_frames() < SECTOR / BYTES_PER_FRAME as usize {
            return;
        }
        let mut sector = [0u8; SECTOR];
        // Trames entières, quitte à lire sur deux secteurs : `read` s'arrête au bout du secteur,
        // et un son qui ne commence pas sur un multiple de 4 (246 chez ffmpeg) y coupait une
        // trame en deux. Les 2 octets restants étaient perdus, gauche et droite inversées
        // ensuite (émulateur, 23/11/2026).
        let wanted = (self.remaining as usize).min(SECTOR) & !(BYTES_PER_FRAME as usize - 1);
        let count = self.file.read_all(CURSOR, volume, &mut sector[..wanted]);
        if count == 0 {
            self.remaining = 0;
            return;
        }
        self.remaining -= count as u32;
        for frame in sector[..count].chunks_exact(BYTES_PER_FRAME as usize) {
            sink.push_16(i16::from_le_bytes([frame[0], frame[1]]), i16::from_le_bytes([frame[2], frame[3]]));
        }
    }

    /// Vrai s'il reste du son à lire et de la place pour lui.
    pub fn busy(&self, sink: &Sink) -> bool {
        !self.finished() && sink.free_frames() >= SECTOR / BYTES_PER_FRAME as usize
    }

    pub fn finished(&self) -> bool {
        self.remaining < BYTES_PER_SAMPLE as u32
    }

    pub fn hertz(&self) -> u32 {
        self.hertz
    }

    pub fn duration_ms(&self) -> u32 {
        self.duration_ms
    }
}
