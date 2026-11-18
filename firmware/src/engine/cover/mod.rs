//! Pochette d'un morceau : où elle est dans le fichier, et l'image réduite qu'on en tire.
//!
//! `locate` trouve l'image, et `jpeg` la décode petit à petit. Le résultat est gardé en
//! mémoire : l'écran le redessine sans tout recommencer.
pub mod jpeg;

use crate::engine::codecs::format::Format;
use crate::engine::storage::fat::{Entry, Volume};
use crate::engine::tags::reader::{Bytes, Reader};

/// Côté du carré dans lequel la pochette est réduite, relevé sur le firmware d'origine.
pub const SIZE: usize = 125;

/// Mémoire libre au-dessus de la pile, voir `firmware/link.x`.
const PICTURE_ADDRESS: usize = 0x0307_F000;

const ID3_HEADER: usize = 10;
const JPEG_START: [u8; 2] = [0xFF, 0xD8];
const FLAC_MARK: &[u8; 4] = b"fLaC";
const FLAC_LAST_BLOCK: u8 = 0x80;
const FLAC_TYPE_MASK: u8 = 0x7F;
const FLAC_PICTURE: u8 = 6;
/// Dans un bloc FLAC, après les textes : largeur, hauteur, profondeur et couleurs.
const FLAC_PICTURE_SIZES: u32 = 16;
/// Assez pour trouver le début de l'image dans une frame ID3.
const APIC_HEAD: usize = 128;

/// Pixels de la pochette, ligne par ligne, avec `SIZE` pixels par ligne.
pub fn picture() -> &'static mut [u16; SIZE * SIZE] {
    unsafe { &mut *(PICTURE_ADDRESS as *mut [u16; SIZE * SIZE]) }
}

/// Emplacement de l'image dans le fichier.
#[derive(Clone, Copy)]
pub struct Place {
    pub offset: u32,
    pub length: u32,
}

fn synchsafe(b: [u8; 4]) -> u32 {
    (b[0] as u32 & 0x7F) << 21 | (b[1] as u32 & 0x7F) << 14 | (b[2] as u32 & 0x7F) << 7 | (b[3] as u32 & 0x7F)
}

/// Cherche la frame APIC, et dans celle-ci le début du JPEG.
fn locate_id3(reader: &mut Reader) -> Option<Place> {
    let header = reader.array::<ID3_HEADER>()?;
    if &header[..3] != b"ID3" || header[3] < 3 {
        return None;
    }
    let version = header[3];
    let end = ID3_HEADER as u32 + synchsafe([header[6], header[7], header[8], header[9]]);
    while reader.position() + (ID3_HEADER as u32) <= end {
        let head = reader.array::<ID3_HEADER>()?;
        if head[0] == 0 {
            return None;
        }
        let bytes = [head[4], head[5], head[6], head[7]];
        let size = if version >= 4 { synchsafe(bytes) } else { u32::from_be_bytes(bytes) };
        let content = reader.position();
        if &head[..4] == b"APIC" {
            let mut start = [0u8; APIC_HEAD];
            let count = reader.read(&mut start);
            let at = start[..count].windows(2).position(|pair| pair == JPEG_START)? as u32;
            return Some(Place { offset: content + at, length: size - at });
        }
        reader.seek(content + size);
    }
    None
}

/// Cherche le bloc d'image d'un FLAC.
fn locate_flac(reader: &mut Reader) -> Option<Place> {
    if &reader.array::<4>()? != FLAC_MARK {
        return None;
    }
    loop {
        let head = reader.array::<4>()?;
        let size = u32::from_be_bytes([0, head[1], head[2], head[3]]);
        let content = reader.position();
        if head[0] & FLAC_TYPE_MASK == FLAC_PICTURE {
            reader.skip(4);
            let mime = u32::from_be_bytes(reader.array::<4>()?);
            reader.skip(mime);
            let description = u32::from_be_bytes(reader.array::<4>()?);
            reader.skip(description + FLAC_PICTURE_SIZES);
            let length = u32::from_be_bytes(reader.array::<4>()?);
            return Some(Place { offset: reader.position(), length });
        }
        if head[0] & FLAC_LAST_BLOCK != 0 {
            return None;
        }
        reader.seek(content + size);
    }
}

/// Trouve la pochette d'un morceau, s'il en a une.
pub fn locate(entry: &Entry, volume: &mut Volume, format: Format) -> Option<Place> {
    let mut reader = Reader::new(entry, volume);
    match format {
        Format::Mp3 => locate_id3(&mut reader),
        Format::Flac => locate_flac(&mut reader),
        _ => None,
    }
}
