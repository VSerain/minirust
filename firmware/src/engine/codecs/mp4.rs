//! Conteneur MP4 : juste assez pour savoir s'il contient de l'AAC ou de l'ALAC, que ce
//! firmware ne lit pas.
//!
//! Le fichier est une suite de boîtes : une taille, un nom, puis le contenu. La
//! description des pistes est dans la boîte `moov`, où figure le nom du codec.
use crate::engine::storage::fat::Volume;
use crate::engine::storage::file::File;

const CURSOR: usize = 0;
const BOX_HEADER: usize = 8;
const SCAN_LIMIT: u32 = 256 * 1024;
const NAME_ALAC: u32 = u32::from_be_bytes(*b"alac");
const NAME_AAC: u32 = u32::from_be_bytes(*b"mp4a");

/// Cherche le nom du codec dans `moov`.
fn scan(file: &mut File, volume: &mut Volume, length: u32) -> bool {
    let mut window = 0u32;
    let mut buffer = [0u8; 256];
    let mut left = length.min(SCAN_LIMIT);
    while left > 0 {
        let count = file.read_all(CURSOR, volume, &mut buffer);
        if count == 0 {
            break;
        }
        for byte in &buffer[..count] {
            window = window << 8 | *byte as u32;
            match window {
                NAME_ALAC => return true,
                NAME_AAC => return false,
                _ => {}
            }
        }
        left = left.saturating_sub(count as u32);
    }
    false
}

pub fn is_alac(file: &mut File, volume: &mut Volume) -> bool {
    let mut position = 0;
    let found = loop {
        file.seek(CURSOR, position);
        let mut header = [0u8; BOX_HEADER];
        if file.read_all(CURSOR, volume, &mut header) < BOX_HEADER {
            break false;
        }
        let size = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
        if &header[4..] == b"moov" {
            break scan(file, volume, size);
        }
        // Une taille de 0 ou 1 signale une boîte spéciale, sans intérêt ici.
        if size <= 1 {
            break false;
        }
        position += size;
    };
    file.seek(CURSOR, 0);
    found
}
