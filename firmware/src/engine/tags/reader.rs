//! Lecture d'un fichier octet par octet, pour les tags.
use crate::engine::storage::fat::{Entry, Volume};
use crate::engine::storage::file::File;

const CURSOR: usize = 0;

/// Source d'octets lue dans l'ordre : un fichier, ou les pages d'un flux OGG.
pub trait Bytes {
    /// Remplit `out` si possible, et renvoie le nombre d'octets lus.
    fn read(&mut self, out: &mut [u8]) -> usize;
    fn skip(&mut self, count: u32);

    fn le32(&mut self) -> Option<u32> {
        let mut bytes = [0u8; 4];
        (self.read(&mut bytes) == bytes.len()).then_some(u32::from_le_bytes(bytes))
    }
}

pub struct Reader<'a> {
    file: File,
    volume: &'a mut Volume,
}

impl<'a> Reader<'a> {
    pub fn new(entry: &Entry, volume: &'a mut Volume) -> Reader<'a> {
        Reader { file: File::new(entry), volume }
    }

    pub fn size(&self) -> u32 {
        self.file.size()
    }

    pub fn position(&self) -> u32 {
        self.file.position(CURSOR)
    }

    pub fn seek(&mut self, position: u32) {
        self.file.seek(CURSOR, position);
    }

    /// Lit `N` octets exactement.
    pub fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let mut bytes = [0u8; N];
        (self.read(&mut bytes) == N).then_some(bytes)
    }
}

impl Bytes for Reader<'_> {
    fn read(&mut self, out: &mut [u8]) -> usize {
        self.file.read_all(CURSOR, self.volume, out)
    }

    fn skip(&mut self, count: u32) {
        let position = self.position().saturating_add(count);
        self.seek(position);
    }
}
