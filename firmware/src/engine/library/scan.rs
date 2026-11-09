//! Mise à jour de la médiathèque : parcourt les supports, lit les tags, puis classe.
//!
//! Le classement a besoin de mémoire : il prend l'anneau audio, libre puisque la lecture
//! est arrêtée pendant la mise à jour.
use super::database::{self, Group, Header, Order, Playlist, Track, TrackRef, MAX_GROUPS, MAX_PLAYLISTS, MAX_TRACKS};
use crate::engine::codecs::format::Format;
use crate::engine::playback::ring;
use crate::engine::storage::drives::{Drive, Drives};
use crate::engine::storage::fat::{Entry, Volume};
use crate::engine::tags::Tags;
use crate::resources::texts::Label;
use core::cmp::Ordering;

const MAX_DEPTH: usize = 16;
const ENTRIES_PER_READ: usize = 8;
const KEY_CHARS: usize = 14;

/// Ce qu'on trie : un numéro de morceau et le début de sa clé.
#[derive(Clone, Copy)]
struct Key {
    id: u16,
    chars: [u16; KEY_CHARS],
}

fn keys() -> &'static mut [Key] {
    const _: () = assert!(MAX_TRACKS * core::mem::size_of::<Key>() <= ring::CAPACITY_BYTES);
    unsafe { core::slice::from_raw_parts_mut(ring::scratch() as *mut Key, MAX_TRACKS) }
}

/// Nom sans extension, comme dans les listes du firmware d'origine.
fn name_label(entry: &Entry) -> Label {
    let name = entry.name();
    let end = name.iter().rposition(|c| *c == b'.' as u16).unwrap_or(name.len());
    let mut label = Label::EMPTY;
    for c in &name[..end] {
        label.push(*c);
    }
    label
}

fn add_track(volume: &mut Volume, drive: Drive, folder: u32, entry: &Entry, count: &mut usize, progress: &mut impl FnMut()) {
    progress();
    let Some(format) = Format::of(entry) else { return };
    let tags = Tags::read(entry, volume, format);
    let place = TrackRef { drive, folder, offset: entry.offset };
    // Le titre des tags, ou à défaut le nom du fichier sans extension : « Truc » plutôt que
    // « 01-Truc ». L'origine montre le nom du fichier ; choix voulu.
    Track { place, name: tags.title, artist: tags.artist, album: tags.album, genre: tags.genre }.write(*count);
    *count += 1;
}

/// Ce que la mise à jour a compté jusqu'ici.
struct Counts {
    tracks: usize,
    playlists: usize,
}

/// Relève une liste `.m3u`. Le firmware d'origine laisse sa rubrique M3U vide ; nous y
/// mettons les listes trouvées sur les supports. Choix voulu.
fn add_playlist(drive: Drive, folder: u32, entry: &Entry, counts: &mut Counts) {
    if counts.playlists < MAX_PLAYLISTS && (entry.has_extension(b".m3u") || entry.has_extension(b".m3u8")) {
        let place = TrackRef { drive, folder, offset: entry.offset };
        Playlist { place, name: name_label(entry) }.write(counts.playlists);
        counts.playlists += 1;
    }
}

/// Parcourt un support en profondeur, sans récursion.
fn scan_drive(volume: &mut Volume, drive: Drive, counts: &mut Counts, progress: &mut impl FnMut()) {
    let mut stack = [(0u32, 0u32); MAX_DEPTH];
    let mut depth = 1;
    stack[0] = (volume.root(), 0);
    while depth > 0 && counts.tracks < MAX_TRACKS {
        let (folder, start) = stack[depth - 1];
        let mut batch = [Entry::EMPTY; ENTRIES_PER_READ];
        let mut found = 0;
        let next = volume.list_from(folder, start, |entry| {
            batch[found] = entry;
            found += 1;
            found < ENTRIES_PER_READ
        });
        match next {
            Some(position) => stack[depth - 1].1 = position,
            None => depth -= 1,
        }
        for entry in &batch[..found] {
            if entry.directory {
                if depth < MAX_DEPTH {
                    stack[depth] = (entry.cluster, 0);
                    depth += 1;
                }
            } else {
                if counts.tracks < MAX_TRACKS {
                    add_track(volume, drive, folder, entry, &mut counts.tracks, progress);
                }
                add_playlist(drive, folder, entry, counts);
            }
        }
    }
}

/// Majuscule ramenée à sa minuscule, pour l'ASCII et les lettres accentuées latines :
/// « b » se range avant « Zèbre ».
fn fold(c: u16) -> u16 {
    match c {
        0x41..=0x5A | 0xC0..=0xD6 | 0xD8..=0xDE => c + 0x20,
        _ => c,
    }
}

/// Compare deux textes sans tenir compte de la casse.
fn compare_text(a: &[u16], b: &[u16]) -> Ordering {
    a.iter().map(|c| fold(*c)).cmp(b.iter().map(|c| fold(*c)))
}

fn key_of(id: usize, text: &Label) -> Key {
    let mut chars = [0; KEY_CHARS];
    for (slot, c) in chars.iter_mut().zip(text.as_slice()) {
        *slot = fold(*c);
    }
    Key { id: id as u16, chars }
}

/// Compare deux morceaux dans un classement : la valeur du groupe, puis l'album pour
/// regrouper ceux d'un artiste ou d'un genre, enfin le nom du fichier.
fn compare(order: Order, a: &Key, b: &Key) -> Ordering {
    let by_key = a.chars.cmp(&b.chars);
    if by_key != Ordering::Equal {
        return by_key;
    }
    let (Some(first), Some(second)) = (Track::read(a.id as usize), Track::read(b.id as usize)) else { return Ordering::Equal };
    compare_text(first.group_of(order).as_slice(), second.group_of(order).as_slice())
        .then_with(|| compare_text(first.album.as_slice(), second.album.as_slice()))
        .then_with(|| compare_text(first.name.as_slice(), second.name.as_slice()))
}

/// Trie tous les morceaux, enregistre le classement et ses groupes. Renvoie leur nombre.
fn classify(order: Order, count: usize) -> usize {
    let keys = &mut keys()[..count];
    for (id, key) in keys.iter_mut().enumerate() {
        let Some(track) = Track::read(id) else { continue };
        *key = key_of(id, track.group_of(order));
    }
    keys.sort_unstable_by(|a, b| compare(order, a, b));
    database::write_order(order, keys.iter().map(|k| k.id));
    if order == Order::Name {
        return 0;
    }
    let mut groups = 0;
    let mut current = Group { first: 0, count: 0, name: Label::EMPTY };
    for (position, key) in keys.iter().enumerate() {
        let Some(track) = Track::read(key.id as usize) else { continue };
        let name = *track.group_of(order);
        if position == 0 || name.as_slice() != current.name.as_slice() {
            if position != 0 && groups < MAX_GROUPS {
                current.write(order, groups);
                groups += 1;
            }
            current = Group { first: position, count: 0, name };
        }
        current.count += 1;
    }
    if count != 0 && groups < MAX_GROUPS {
        current.write(order, groups);
        groups += 1;
    }
    groups
}

/// Range les listes `.m3u` par nom, dans la zone de travail de l'anneau audio.
fn sort_playlists(count: usize) {
    const _: () = assert!(MAX_PLAYLISTS * core::mem::size_of::<Playlist>() <= ring::CAPACITY_BYTES);
    let all = unsafe { core::slice::from_raw_parts_mut(ring::scratch() as *mut Playlist, MAX_PLAYLISTS) };
    let all = &mut all[..count];
    for (index, slot) in all.iter_mut().enumerate() {
        if let Some(playlist) = Playlist::read(index) {
            *slot = playlist;
        }
    }
    all.sort_unstable_by(|a, b| compare_text(a.name.as_slice(), b.name.as_slice()));
    for (index, playlist) in all.iter().enumerate() {
        playlist.write(index);
    }
}

/// Refait toute la base. La lecture doit être arrêtée.
/// Refait la médiathèque. `progress` est appelée souvent, pour animer l'écran.
pub fn update(drives: &mut Drives, mut progress: impl FnMut()) -> Header {
    let mut counts = Counts { tracks: 0, playlists: 0 };
    for drive in [Drive::Internal, Drive::Card] {
        if let Some(volume) = drives.volume(drive) {
            scan_drive(volume, drive, &mut counts, &mut progress);
        }
    }
    let tracks = counts.tracks;
    sort_playlists(counts.playlists);
    classify(Order::Name, tracks);
    let header = Header {
        tracks,
        artists: classify(Order::Artist, tracks),
        albums: classify(Order::Album, tracks),
        genres: classify(Order::Genre, tracks),
        playlists: counts.playlists,
        signatures: [drives.signature(Drive::Internal), drives.signature(Drive::Card)],
    };
    header.save();
    header
}
