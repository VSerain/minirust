//! Tags WAV : le bloc `LIST` de type `INFO`, ou un bloc `id3 `.
use super::id3;
use super::reader::{Bytes, Reader};
use super::{text, Field, Tags};

const RIFF_HEADER: u32 = 12;
const CHUNK_HEADER: u32 = 8;
const VALUE_BYTES: usize = 256;

fn field_of(name: &[u8]) -> Option<Field> {
    match name {
        b"INAM" => Some(Field::Title),
        b"IART" => Some(Field::Artist),
        b"IPRD" => Some(Field::Album),
        b"IGNR" => Some(Field::Genre),
        _ => None,
    }
}

fn read_info(reader: &mut Reader, start: u32, end: u32, tags: &mut Tags) {
    let mut at = start;
    while at + CHUNK_HEADER <= end {
        reader.seek(at);
        let Some(head) = reader.array::<{ CHUNK_HEADER as usize }>() else { return };
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
        if let Some(field) = field_of(&head[..4]) {
            let mut value = [0u8; VALUE_BYTES];
            let count = reader.read(&mut value[..VALUE_BYTES.min(size as usize)]);
            text::utf8(&value[..count], tags.field(field));
        }
        // Les blocs commencent toujours sur un octet pair.
        at += CHUNK_HEADER + size + (size & 1);
    }
}

pub fn read(reader: &mut Reader, tags: &mut Tags) {
    let mut at = RIFF_HEADER;
    while at + CHUNK_HEADER <= reader.size() {
        reader.seek(at);
        let Some(head) = reader.array::<{ CHUNK_HEADER as usize }>() else { return };
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
        let content = at + CHUNK_HEADER;
        match &head[..4] {
            b"LIST" if reader.array::<4>() == Some(*b"INFO") => read_info(reader, content + 4, content + size, tags),
            b"id3 " | b"ID3 " => id3::read_here(reader, tags),
            _ => {}
        }
        at = content.saturating_add(size).saturating_add(size & 1);
    }
}
