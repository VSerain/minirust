//! ID3 : le format de tags du MP3, repris par d'autres.
//!
//! La version 2 est au début du fichier : un en-tête, puis des « frames » faites d'un
//! nom, d'une taille et d'un contenu. La version 1 occupe les 128 derniers octets.
use super::reader::{Bytes, Reader};
use super::{text, Field, Tags};
use crate::resources::texts::Label;

const HEADER_BYTES: u32 = 10;
const FLAG_EXTENDED_HEADER: u8 = 0x40;
/// Partie d'une frame qu'on regarde : une pochette en fait des centaines de milliers.
const VALUE_BYTES: usize = 256;
const V1_BYTES: u32 = 128;
const V1_FIELD: usize = 30;
const DSF_POINTER_AT: u32 = 20;

const ENCODING_LATIN1: u8 = 0;
const ENCODING_UTF16_BOM: u8 = 1;
const ENCODING_UTF16_BE: u8 = 2;

fn synchsafe(b: [u8; 4]) -> u32 {
    (b[0] as u32 & 0x7F) << 21 | (b[1] as u32 & 0x7F) << 14 | (b[2] as u32 & 0x7F) << 7 | (b[3] as u32 & 0x7F)
}

fn field_of(name: &[u8]) -> Option<Field> {
    match name {
        b"TIT2" | b"TT2" => Some(Field::Title),
        b"TPE1" | b"TP1" => Some(Field::Artist),
        b"TALB" | b"TAL" => Some(Field::Album),
        b"TCON" | b"TCO" => Some(Field::Genre),
        b"TRCK" | b"TRK" => Some(Field::Track),
        b"TPOS" | b"TPA" => Some(Field::Disc),
        _ => None,
    }
}

fn decode(value: &[u8], out: &mut Label) {
    let Some((encoding, bytes)) = value.split_first() else { return };
    match *encoding {
        ENCODING_LATIN1 => text::latin1(bytes, out),
        ENCODING_UTF16_BOM => text::utf16_bom(bytes, out),
        ENCODING_UTF16_BE => text::utf16_be(bytes, out),
        _ => text::utf8(bytes, out),
    }
}

/// Lit les frames de la version 2 placée à la position courante. Faux s'il n'y en a pas.
fn read_v2(reader: &mut Reader, tags: &mut Tags) -> bool {
    let start = reader.position();
    let Some(header) = reader.array::<{ HEADER_BYTES as usize }>() else { return false };
    if &header[..3] != b"ID3" {
        return false;
    }
    let version = header[3];
    let end = start + HEADER_BYTES + synchsafe([header[6], header[7], header[8], header[9]]);
    if header[5] & FLAG_EXTENDED_HEADER != 0 {
        let Some(size) = reader.array::<4>() else { return true };
        let size = if version >= 4 { synchsafe(size).saturating_sub(4) } else { u32::from_be_bytes(size) };
        reader.skip(size);
    }
    // Version 2 : nom de 3 octets, taille de 3. Ensuite : 4 et 4, plus 2 octets de drapeaux.
    let name_bytes = if version == 2 { 3 } else { 4 };
    while reader.position() + HEADER_BYTES <= end {
        let Some(head) = reader.array::<{ HEADER_BYTES as usize }>() else { break };
        if head[0] == 0 {
            break;
        }
        let (size, used) = match version {
            2 => (u32::from_be_bytes([0, head[3], head[4], head[5]]), 6),
            3 => (u32::from_be_bytes([head[4], head[5], head[6], head[7]]), 10),
            _ => (synchsafe([head[4], head[5], head[6], head[7]]), 10),
        };
        let content = reader.position() - HEADER_BYTES + used;
        if let Some(field) = field_of(&head[..name_bytes]) {
            let mut value = [0u8; VALUE_BYTES];
            reader.seek(content);
            let count = reader.read(&mut value[..VALUE_BYTES.min(size as usize)]);
            decode(&value[..count], tags.field(field));
        }
        reader.seek(content + size);
    }
    true
}

/// Version 1 : titre, artiste et album sur 30 octets chacun, après la marque `TAG`.
fn read_v1(reader: &mut Reader, tags: &mut Tags) {
    if reader.size() < V1_BYTES {
        return;
    }
    reader.seek(reader.size() - V1_BYTES);
    let Some(tag) = reader.array::<{ V1_BYTES as usize }>() else { return };
    if &tag[..3] != b"TAG" {
        return;
    }
    let fields = [Field::Title, Field::Artist, Field::Album];
    for (field, value) in fields.into_iter().zip(tag[3..].chunks_exact(V1_FIELD)) {
        text::latin1(value, tags.field(field));
    }
}

pub fn read_file(reader: &mut Reader, tags: &mut Tags) {
    read_v2(reader, tags);
    if tags.title.is_empty() {
        read_v1(reader, tags);
    }
}

/// Lit une version 2 rangée à la position courante, comme dans un bloc WAV.
pub fn read_here(reader: &mut Reader, tags: &mut Tags) {
    read_v2(reader, tags);
}

/// Un DSF donne dans son en-tête l'emplacement de ses tags.
pub fn read_dsf(reader: &mut Reader, tags: &mut Tags) {
    reader.seek(DSF_POINTER_AT);
    if let Some(pointer) = reader.le32() {
        if pointer != 0 {
            reader.seek(pointer);
            read_v2(reader, tags);
        }
    }
}
