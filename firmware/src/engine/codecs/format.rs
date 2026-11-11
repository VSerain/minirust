//! Formats audio reconnus par leur extension.
//!
//! L'ALAC est retiré exprès : en 24 bits/96 kHz, son décodeur demande plus que nos 96 MHz,
//! et le format sert peu. Un `.m4a` qui en contient est refusé, comme un fichier illisible.
use super::mp4;
use crate::engine::storage::fat::{Entry, Volume};
use crate::engine::storage::file::File;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Mp3,
    Wma,
    Aac,
    Wav,
    Ogg,
    Flac,
    Ape,
    Dff,
    Dsf,
}

const EXTENSIONS: [(&[u8], Format); 10] = [
    (b".mp3", Format::Mp3),
    (b".wma", Format::Wma),
    (b".aac", Format::Aac),
    (b".m4a", Format::Aac),
    (b".wav", Format::Wav),
    (b".ogg", Format::Ogg),
    (b".flac", Format::Flac),
    (b".ape", Format::Ape),
    (b".dff", Format::Dff),
    (b".dsf", Format::Dsf),
];

impl Format {
    /// Format d'après l'extension seule.
    pub fn of(entry: &Entry) -> Option<Format> {
        EXTENSIONS.iter().find(|(extension, _)| entry.has_extension(extension)).map(|(_, format)| *format)
    }

    /// Format exact : ouvre le conteneur quand l'extension ne suffit pas. `None` pour un
    /// `.m4a` en ALAC, format retiré.
    pub fn detect(entry: &Entry, file: &mut File, volume: &mut Volume) -> Option<Format> {
        match Format::of(entry)? {
            Format::Aac if mp4::is_alac(file, volume) => None,
            format => Some(format),
        }
    }

    /// Numéro du décodeur, celui que le firmware d'origine envoie au cœur 1.
    pub fn stock_id(self) -> u32 {
        match self {
            Format::Mp3 => 0,
            Format::Wma => 1,
            Format::Aac => 2,
            Format::Wav => 3,
            Format::Ogg => 4,
            Format::Flac => 6,
            // Déduits de l'ordre des modules, sans fichier de test pour le confirmer.
            Format::Ape => 8,
            Format::Dff => 9,
            Format::Dsf => 10,
        }
    }

    pub fn name(self) -> &'static [u8] {
        match self {
            Format::Mp3 => b"MP3",
            Format::Wma => b"WMA",
            Format::Aac => b"AAC",
            Format::Wav => b"WAV",
            Format::Ogg => b"OGG",
            Format::Flac => b"FLAC",
            Format::Ape => b"APE",
            Format::Dff => b"DFF",
            Format::Dsf => b"DSF",
        }
    }
}
