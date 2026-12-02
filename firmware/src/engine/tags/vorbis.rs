//! Commentaires Vorbis, utilisés par FLAC : une liste de `CLE=valeur` en UTF-8.
use super::reader::{Bytes, Reader};
use super::{text, Field, Tags};

const VALUE_BYTES: usize = 256;
const FLAC_LAST_BLOCK: u8 = 0x80;
const FLAC_TYPE_MASK: u8 = 0x7F;
const FLAC_COMMENTS: u8 = 4;

fn field_of(key: &[u8]) -> Option<Field> {
    let same = |name: &[u8]| key.eq_ignore_ascii_case(name);
    if same(b"TITLE") {
        Some(Field::Title)
    } else if same(b"ARTIST") {
        Some(Field::Artist)
    } else if same(b"ALBUM") {
        Some(Field::Album)
    } else if same(b"GENRE") {
        Some(Field::Genre)
    } else if same(b"TRACKNUMBER") {
        Some(Field::Track)
    } else if same(b"DISCNUMBER") {
        Some(Field::Disc)
    } else {
        None
    }
}

fn read_comments(source: &mut impl Bytes, tags: &mut Tags) {
    let Some(vendor) = source.le32() else { return };
    source.skip(vendor);
    let Some(count) = source.le32() else { return };
    for _ in 0..count {
        let Some(length) = source.le32() else { return };
        let mut value = [0u8; VALUE_BYTES];
        let wanted = VALUE_BYTES.min(length as usize);
        let got = source.read(&mut value[..wanted]);
        source.skip(length - got as u32);
        let Some(equal) = value[..got].iter().position(|b| *b == b'=') else { continue };
        if let Some(field) = field_of(&value[..equal]) {
            let label = tags.field(field);
            // Une clé répétée (plusieurs artistes) : on garde la première.
            if label.is_empty() {
                text::utf8(&value[equal + 1..got], label);
            }
        }
    }
}

pub fn read_flac(reader: &mut Reader, tags: &mut Tags) {
    if reader.array::<4>() != Some(*b"fLaC") {
        return;
    }
    while let Some(head) = reader.array::<4>() {
        let length = u32::from_be_bytes([0, head[1], head[2], head[3]]);
        if head[0] & FLAC_TYPE_MASK == FLAC_COMMENTS {
            return read_comments(reader, tags);
        }
        if head[0] & FLAC_LAST_BLOCK != 0 {
            return;
        }
        reader.skip(length);
    }
}
