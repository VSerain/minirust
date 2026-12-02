//! Paroles synchronisées, lues dans un fichier `.lrc` à côté du morceau.
//!
//! Chaque ligne commence par un ou plusieurs repères `[mm:ss.xx]`. Comme le firmware
//! d'origine, on ne garde que les secondes entières. Seule la position du texte dans le
//! fichier est gardée en mémoire : il est relu quand une ligne devient d'actualité.
use crate::engine::storage::fat::{Entry, Volume};
use crate::engine::storage::file::File;
use crate::resources::texts::Label;
use minirust_sdk::mmc::SECTOR;

const MAX_LINES: usize = 512;
const MAX_LINE_BYTES: usize = 256;
const CURSOR: usize = 0;
const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];
const SECONDS_PER_MINUTE: u32 = 60;

#[derive(Clone, Copy)]
struct Line {
    second: u32,
    offset: u32,
    length: u16,
}

static mut LINES: [Line; MAX_LINES] = [Line { second: 0, offset: 0, length: 0 }; MAX_LINES];

fn lines() -> &'static mut [Line; MAX_LINES] {
    unsafe { &mut *core::ptr::addr_of_mut!(LINES) }
}

pub struct Lyrics {
    file: Entry,
    count: usize,
}

/// Lit un repère `[mm:ss...]` au début de `text`. Renvoie les secondes et sa longueur.
fn parse_stamp(text: &[u8]) -> Option<(u32, usize)> {
    if text.first() != Some(&b'[') {
        return None;
    }
    let end = text.iter().position(|c| *c == b']')?;
    let inside = &text[1..end];
    let colon = inside.iter().position(|c| *c == b':')?;
    let number = |digits: &[u8]| -> Option<u32> {
        if digits.is_empty() {
            return None;
        }
        digits.iter().try_fold(0u32, |sum, c| c.is_ascii_digit().then(|| sum * 10 + (*c - b'0') as u32))
    };
    let seconds = &inside[colon + 1..];
    let whole = seconds.iter().position(|c| !c.is_ascii_digit()).unwrap_or(seconds.len());
    Some((number(&inside[..colon])? * SECONDS_PER_MINUTE + number(&seconds[..whole])?, end + 1))
}

/// Range une ligne à sa place : les fichiers ne sont pas toujours dans l'ordre.
fn insert(count: &mut usize, line: Line) {
    if *count == MAX_LINES {
        return;
    }
    let all = lines();
    let mut at = *count;
    while at > 0 && all[at - 1].second > line.second {
        all[at] = all[at - 1];
        at -= 1;
    }
    all[at] = line;
    *count += 1;
}

/// Note les repères d'une ligne du fichier, qui commence à l'octet `start`.
fn parse_line(text: &[u8], start: u32, count: &mut usize) {
    let mut stamps = [0u32; 8];
    let (mut found, mut skipped) = (0, 0);
    while let Some((second, length)) = parse_stamp(&text[skipped..]) {
        if found < stamps.len() {
            stamps[found] = second;
            found += 1;
        }
        skipped += length;
    }
    for second in &stamps[..found] {
        insert(count, Line { second: *second, offset: start + skipped as u32, length: (text.len() - skipped) as u16 });
    }
}

fn read_lines(entry: &Entry, volume: &mut Volume) -> usize {
    let mut file = File::new(entry);
    let mut buffer = [0u8; SECTOR];
    let mut line = [0u8; MAX_LINE_BYTES];
    let (mut count, mut length, mut position, mut start) = (0, 0, 0u32, 0u32);
    loop {
        let read = file.read(CURSOR, volume, buffer.as_mut_ptr(), SECTOR);
        if read == 0 {
            break;
        }
        for byte in &buffer[..read] {
            position += 1;
            if matches!(byte, b'\n' | b'\r') {
                parse_line(&line[..length], start, &mut count);
                length = 0;
                start = position;
            } else if length < MAX_LINE_BYTES {
                // Le BOM n'a pas sa place dans le premier repère.
                if position as usize <= BOM.len() && BOM[position as usize - 1] == *byte {
                    start = position;
                    continue;
                }
                line[length] = *byte;
                length += 1;
            }
        }
    }
    parse_line(&line[..length], start, &mut count);
    count
}

/// Vrai si `candidate` porte le nom du morceau, avec l'extension `.lrc`.
fn matches_track(candidate: &Entry, track: &Entry) -> bool {
    let stem = |name: &[u16]| name.iter().rposition(|c| *c == b'.' as u16).unwrap_or(name.len());
    let lower = |c: u16| if (b'A' as u16..=b'Z' as u16).contains(&c) { c + 32 } else { c };
    let (a, b) = (candidate.name(), track.name());
    let (a, b) = (&a[..stem(a)], &b[..stem(b)]);
    candidate.has_extension(b"lrc") && a.len() == b.len() && a.iter().zip(b).all(|(x, y)| lower(*x) == lower(*y))
}

impl Lyrics {
    /// Cherche les paroles du morceau `track`, rangé dans `folder`.
    pub fn open(volume: &mut Volume, folder: u32, track: &Entry) -> Option<Lyrics> {
        let mut file = None;
        volume.list_from(folder, 0, |entry| {
            if !entry.directory && matches_track(&entry, track) {
                file = Some(entry);
                return false;
            }
            true
        });
        let file = file?;
        let count = read_lines(&file, volume);
        (count != 0).then_some(Lyrics { file, count })
    }

    /// Ligne à afficher à la seconde `second`. Avant la première, il n'y en a pas.
    pub fn line_at(&self, second: u32) -> Option<usize> {
        let all = &lines()[..self.count];
        all.iter().rposition(|line| line.second <= second)
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// Texte de la ligne `index`, en UTF-8 ou à défaut en Latin-1.
    pub fn text(&self, volume: &mut Volume, index: usize) -> Label {
        let line = lines()[index];
        let mut bytes = [0u8; MAX_LINE_BYTES];
        let length = (line.length as usize).min(MAX_LINE_BYTES);
        let mut file = File::new(&self.file);
        file.seek(CURSOR, line.offset);
        let read = file.read(CURSOR, volume, bytes.as_mut_ptr(), length);
        let mut label = Label::EMPTY;
        match core::str::from_utf8(&bytes[..read]) {
            Ok(text) => text.encode_utf16().for_each(|unit| label.push(unit)),
            Err(_) => bytes[..read].iter().for_each(|byte| label.push(*byte as u16)),
        }
        label
    }
}
