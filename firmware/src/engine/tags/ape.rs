//! Tags APE : un pied de 32 octets en fin de fichier, précédé des éléments. Chaque
//! élément donne sa taille, ses drapeaux, sa clé terminée par un zéro, puis sa valeur.
use super::reader::{Bytes, Reader};
use super::{text, Field, Tags};

const FOOTER_BYTES: u32 = 32;
const V1_BYTES: u32 = 128;
const KEY_BYTES: usize = 32;
const VALUE_BYTES: usize = 256;

fn field_of(key: &[u8]) -> Option<Field> {
    let same = |name: &[u8]| key.eq_ignore_ascii_case(name);
    if same(b"Title") {
        Some(Field::Title)
    } else if same(b"Artist") {
        Some(Field::Artist)
    } else if same(b"Album") {
        Some(Field::Album)
    } else if same(b"Genre") {
        Some(Field::Genre)
    } else if same(b"Track") {
        Some(Field::Track)
    } else if same(b"Disc") {
        Some(Field::Disc)
    } else {
        None
    }
}

fn read_key(reader: &mut Reader, key: &mut [u8; KEY_BYTES]) -> Option<usize> {
    for at in 0..KEY_BYTES {
        let [byte] = reader.array::<1>()?;
        if byte == 0 {
            return Some(at);
        }
        key[at] = byte;
    }
    None
}

/// Lit le pied placé `after` octets avant la fin. Faux s'il n'y est pas.
fn read_at(reader: &mut Reader, after: u32, tags: &mut Tags) -> bool {
    let Some(footer_at) = reader.size().checked_sub(FOOTER_BYTES + after) else { return false };
    reader.seek(footer_at);
    let Some(footer) = reader.array::<{ FOOTER_BYTES as usize }>() else { return false };
    if &footer[..8] != b"APETAGEX" {
        return false;
    }
    let size = u32::from_le_bytes([footer[12], footer[13], footer[14], footer[15]]);
    let count = u32::from_le_bytes([footer[16], footer[17], footer[18], footer[19]]);
    reader.seek((footer_at + FOOTER_BYTES).saturating_sub(size));
    for _ in 0..count {
        let Some(length) = reader.le32() else { return true };
        reader.skip(4);
        let mut key = [0u8; KEY_BYTES];
        let Some(key_length) = read_key(reader, &mut key) else { return true };
        let next = reader.position() + length;
        if let Some(field) = field_of(&key[..key_length]) {
            let mut value = [0u8; VALUE_BYTES];
            let got = reader.read(&mut value[..VALUE_BYTES.min(length as usize)]);
            text::utf8(&value[..got], tags.field(field));
        }
        reader.seek(next);
    }
    true
}

pub fn read(reader: &mut Reader, tags: &mut Tags) {
    if !read_at(reader, 0, tags) {
        read_at(reader, V1_BYTES, tags);
    }
}
