//! Tags WMA. Le fichier ASF commence par un objet d'en-tête qui contient d'autres
//! objets, reconnus à leur identifiant de 16 octets.
use super::reader::{Bytes, Reader};
use super::{text, Field, Tags};

const GUID_BYTES: usize = 16;
const OBJECT_HEADER: u32 = 24;
const HEADER_EXTRA: u32 = 6;
const VALUE_BYTES: usize = 256;

const GUID_HEADER: [u8; GUID_BYTES] = [0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0, 0xAA, 0, 0x62, 0xCE, 0x6C];
const GUID_DESCRIPTION: [u8; GUID_BYTES] = [0x33, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0, 0xAA, 0, 0x62, 0xCE, 0x6C];
const GUID_EXTENDED: [u8; GUID_BYTES] = [0x40, 0xA4, 0xD0, 0xD2, 0x07, 0xE3, 0xD2, 0x11, 0x97, 0xF0, 0, 0xA0, 0xC9, 0x5E, 0xA8, 0x50];

fn le16(b: &[u8]) -> u32 {
    b[0] as u32 | (b[1] as u32) << 8
}

/// Lit une chaîne UTF-16 de `length` octets dans un champ.
fn read_string(reader: &mut Reader, length: u32, field: Field, tags: &mut Tags) {
    let mut value = [0u8; VALUE_BYTES];
    let wanted = VALUE_BYTES.min(length as usize);
    let count = reader.read(&mut value[..wanted]);
    text::utf16_le(&value[..count], tags.field(field));
    reader.skip(length - count as u32);
}

const ASF_DWORD: u32 = 3;

/// Titre et auteur : cinq longueurs, puis les chaînes dans le même ordre.
fn read_description(reader: &mut Reader, tags: &mut Tags) {
    let Some(lengths) = reader.array::<10>() else { return };
    read_string(reader, le16(&lengths), Field::Title, tags);
    read_string(reader, le16(&lengths[2..]), Field::Artist, tags);
}

fn is_name(raw: &[u8], name: &[u8]) -> bool {
    raw.chunks_exact(2).zip(name).all(|(pair, c)| pair[0] == *c && pair[1] == 0) && raw.len() >= name.len() * 2
}

/// Paires nom et valeur, dont l'album et le genre.
fn read_extended(reader: &mut Reader, tags: &mut Tags) {
    let Some(count) = reader.array::<2>() else { return };
    for _ in 0..le16(&count) {
        let Some(name_length) = reader.array::<2>() else { return };
        let name_length = le16(&name_length);
        let mut name = [0u8; 64];
        let kept = name.len().min(name_length as usize);
        let got = reader.read(&mut name[..kept]);
        reader.skip(name_length - got as u32);
        let Some(value_head) = reader.array::<4>() else { return };
        let length = le16(&value_head[2..]);
        if is_name(&name[..got], b"WM/AlbumTitle") {
            read_string(reader, length, Field::Album, tags);
        } else if is_name(&name[..got], b"WM/Genre") {
            read_string(reader, length, Field::Genre, tags);
        } else if is_name(&name[..got], b"WM/TrackNumber") || is_name(&name[..got], b"WM/PartOfSet") {
            let field = if name[6] == b'T' { Field::Track } else { Field::Disc };
            // Texte, ou nombre de 32 bits (type 3).
            if le16(&value_head) == ASF_DWORD {
                let Some(value) = reader.array::<4>() else { return };
                tags.set_number(field, u32::from_le_bytes(value));
                reader.skip(length.saturating_sub(4));
            } else {
                read_string(reader, length, field, tags);
            }
        } else {
            reader.skip(length);
        }
    }
}

pub fn read(reader: &mut Reader, tags: &mut Tags) {
    let Some(head) = reader.array::<{ OBJECT_HEADER as usize }>() else { return };
    if head[..GUID_BYTES] != GUID_HEADER {
        return;
    }
    let mut at = OBJECT_HEADER + HEADER_EXTRA;
    let end = u32::from_le_bytes([head[16], head[17], head[18], head[19]]);
    while at + OBJECT_HEADER <= end {
        reader.seek(at);
        let Some(object) = reader.array::<{ OBJECT_HEADER as usize }>() else { return };
        let size = u32::from_le_bytes([object[16], object[17], object[18], object[19]]);
        if size < OBJECT_HEADER {
            return;
        }
        if object[..GUID_BYTES] == GUID_DESCRIPTION {
            read_description(reader, tags);
        } else if object[..GUID_BYTES] == GUID_EXTENDED {
            read_extended(reader, tags);
        }
        at += size;
    }
}
