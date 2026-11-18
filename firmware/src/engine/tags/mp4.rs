//! Tags MP4 (AAC) : des boîtes imbriquées, `moov/udta/meta/ilst`.
//!
//! Chaque tag est une boîte qui contient une boîte `data` : 8 octets d'en-tête, 8 de
//! type, puis le texte en UTF-8.
use super::reader::{Bytes, Reader};
use super::{text, Field, Tags};

const BOX_HEADER: u32 = 8;
const META_VERSION_BYTES: u32 = 4;
const DATA_HEADER: u32 = 16;
const VALUE_BYTES: usize = 256;

const FIELDS: [([u8; 4], Field); 4] = [
    ([0xA9, b'n', b'a', b'm'], Field::Title),
    ([0xA9, b'A', b'R', b'T'], Field::Artist),
    ([0xA9, b'a', b'l', b'b'], Field::Album),
    ([0xA9, b'g', b'e', b'n'], Field::Genre),
];

/// Cherche une boîte entre deux positions, et renvoie les limites de son contenu.
fn find(reader: &mut Reader, start: u32, end: u32, name: &[u8; 4]) -> Option<(u32, u32)> {
    let mut at = start;
    while at + BOX_HEADER <= end {
        reader.seek(at);
        let head = reader.array::<{ BOX_HEADER as usize }>()?;
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        if size < BOX_HEADER {
            return None;
        }
        if &head[4..] == name {
            return Some((at + BOX_HEADER, at + size));
        }
        at += size;
    }
    None
}

fn read_item(reader: &mut Reader, start: u32, end: u32, field: Field, tags: &mut Tags) {
    let Some((content, content_end)) = find(reader, start, end, b"data") else { return };
    let first = content - BOX_HEADER + DATA_HEADER;
    let mut value = [0u8; VALUE_BYTES];
    let wanted = VALUE_BYTES.min(content_end.saturating_sub(first) as usize);
    reader.seek(first);
    let count = reader.read(&mut value[..wanted]);
    text::utf8(&value[..count], tags.field(field));
}

/// Piste ou disque : deux octets nuls, puis le numéro sur 16 bits.
fn read_number(reader: &mut Reader, start: u32, end: u32, field: Field, tags: &mut Tags) {
    let Some((content, _)) = find(reader, start, end, b"data") else { return };
    reader.seek(content - BOX_HEADER + DATA_HEADER);
    if let Some(value) = reader.array::<4>() {
        tags.set_number(field, u16::from_be_bytes([value[2], value[3]]) as u32);
    }
}

pub fn read(reader: &mut Reader, tags: &mut Tags) {
    let size = reader.size();
    let Some((start, end)) = find(reader, 0, size, b"moov") else { return };
    let Some((start, end)) = find(reader, start, end, b"udta") else { return };
    let Some((start, end)) = find(reader, start, end, b"meta") else { return };
    let Some((start, end)) = find(reader, start + META_VERSION_BYTES, end, b"ilst") else { return };
    for (name, field) in FIELDS {
        if let Some((item, item_end)) = find(reader, start, end, &name) {
            read_item(reader, item, item_end, field, tags);
        }
    }
    for (name, field) in [(b"trkn", Field::Track), (b"disk", Field::Disc)] {
        if let Some((item, item_end)) = find(reader, start, end, name) {
            read_number(reader, item, item_end, field, tags);
        }
    }
}
