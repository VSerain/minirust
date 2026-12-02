//! Formats audio reconnus par leur extension : ceux que décode notre programme du cœur 1.
//!
//! Les autres formats de l'origine (AAC, OGG, WMA, APE, DSD, ALAC) sont retirés : leurs
//! décodeurs venaient du firmware d'origine. Leurs fichiers ne sont plus listés.
use super::core1_api as api;
use crate::engine::storage::fat::Entry;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Mp3,
    Wav,
    Flac,
}

const EXTENSIONS: [(&[u8], Format); 3] = [(b".mp3", Format::Mp3), (b".wav", Format::Wav), (b".flac", Format::Flac)];

impl Format {
    /// Format d'après l'extension.
    pub fn of(entry: &Entry) -> Option<Format> {
        EXTENSIONS.iter().find(|(extension, _)| entry.has_extension(extension)).map(|(_, format)| *format)
    }

    /// Numéro du format dans notre échange avec le cœur 1.
    pub fn core1_id(self) -> u32 {
        match self {
            Format::Mp3 => api::FORMAT_MP3,
            Format::Wav => api::FORMAT_WAV,
            Format::Flac => api::FORMAT_FLAC,
        }
    }

    pub fn name(self) -> &'static [u8] {
        match self {
            Format::Mp3 => b"MP3",
            Format::Wav => b"WAV",
            Format::Flac => b"FLAC",
        }
    }
}
