//! Listes de lecture `.m3u` : un chemin par ligne, relatif au dossier de la liste.
//!
//! Comme sur le firmware d'origine, les lignes illisibles sont simplement passées.
use super::database::TrackRef;
use crate::engine::storage::drives::Drive;
use crate::engine::storage::fat::{Entry, Volume};
use crate::engine::storage::file::File;
use minirust_sdk::mmc::SECTOR;

const CURSOR: usize = 0;
const MAX_LINE: usize = 512;
const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Compare deux noms sans tenir compte de la casse des lettres ASCII.
fn same_name(a: &[u16], b: &[u16]) -> bool {
    let lower = |c: u16| if (b'A' as u16..=b'Z' as u16).contains(&c) { c + 32 } else { c };
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| lower(*x) == lower(*y))
}

fn find(volume: &mut Volume, folder: u32, name: &[u16]) -> Option<Entry> {
    let mut found = None;
    volume.list_from(folder, 0, |entry| {
        if same_name(entry.name(), name) {
            found = Some(entry);
            return false;
        }
        true
    });
    found
}

/// Décode une suite d'octets UTF-8 ; renvoie le nombre de caractères.
fn decode(bytes: &[u8], out: &mut [u16]) -> usize {
    let text = core::str::from_utf8(bytes).unwrap_or("");
    let mut count = 0;
    for unit in text.encode_utf16() {
        if count == out.len() {
            break;
        }
        out[count] = unit;
        count += 1;
    }
    count
}

/// Suit un chemin depuis `folder`. Accepte `/` et `\`, et un premier `/` pour la racine.
pub fn resolve(volume: &mut Volume, drive: Drive, folder: u32, line: &[u8]) -> Option<TrackRef> {
    let mut current = if matches!(line.first(), Some(b'/' | b'\\')) { volume.root() } else { folder };
    let mut parts = line.split(|c| *c == b'/' || *c == b'\\').filter(|part| !part.is_empty()).peekable();
    while let Some(part) = parts.next() {
        let mut name = [0u16; MAX_LINE];
        let length = decode(part, &mut name);
        let entry = find(volume, current, &name[..length])?;
        if parts.peek().is_none() {
            return (!entry.directory).then_some(TrackRef { drive, folder: current, offset: entry.offset });
        }
        current = if entry.cluster == 0 { volume.root() } else { entry.cluster };
    }
    None
}

/// Lit la liste `entry`, rangée dans `folder`, et donne chaque morceau trouvé à `found`.
pub fn load(volume: &mut Volume, drive: Drive, folder: u32, entry: &Entry, mut found: impl FnMut(TrackRef)) {
    let mut file = File::new(entry);
    let mut line = [0u8; MAX_LINE];
    let mut length = 0;
    let mut first = true;
    let mut use_line = |volume: &mut Volume, bytes: &[u8]| {
        let bytes = bytes.strip_prefix(&BOM).filter(|_| first).unwrap_or(bytes);
        first = false;
        if !bytes.is_empty() && bytes[0] != b'#' {
            if let Some(track) = resolve(volume, drive, folder, bytes) {
                found(track);
            }
        }
    };
    let mut buffer = [0u8; SECTOR];
    loop {
        let count = file.read(CURSOR, volume, buffer.as_mut_ptr(), SECTOR);
        if count == 0 {
            break;
        }
        for byte in &buffer[..count] {
            match byte {
                b'\n' | b'\r' => {
                    use_line(volume, &line[..length]);
                    length = 0;
                }
                _ if length < MAX_LINE => {
                    line[length] = *byte;
                    length += 1;
                }
                _ => {}
            }
        }
    }
    use_line(volume, &line[..length]);
}
