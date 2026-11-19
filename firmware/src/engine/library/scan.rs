//! Mise à jour de la médiathèque : parcourt les supports, lit les tags, puis classe.
//!
//! Le classement a besoin de mémoire : il prend l'anneau audio, libre puisque la lecture
//! est arrêtée pendant la mise à jour.
use crate::engine::sort;
use super::database::{self, Group, Header, Order, Playlist, Track, TrackRef, MAX_GROUPS, MAX_PLAYLISTS, MAX_TRACKS};
use crate::engine::codecs::format::Format;
use crate::engine::playback::ring;
use crate::engine::storage::drives::{Drive, Drives};
use crate::engine::storage::fat::{Entry, Volume};
use crate::engine::tags::Tags;
use crate::engine::trace;
use crate::resources::texts::Label;
use core::cmp::Ordering;

const MAX_DEPTH: usize = 16;
const ENTRIES_PER_READ: usize = 8;
const KEY_CHARS: usize = 10;
/// Artistes au plus dans un même champ, « Waxx, Pomme feat. Jain ».
const MAX_PARTS: u16 = 8;
const FNV_START: u32 = 0x811C_9DC5;
const FNV_PRIME: u32 = 0x0100_0193;

/// Ce qu'on trie : un numéro de morceau, lequel de ses artistes (`part`, pour le classement
/// par artiste), le début de sa clé, l'empreinte de la clé entière et un rang de départage. Tout tient en mémoire : sur le vrai lecteur, relire les deux
/// morceaux à chaque égalité (même artiste, même album) figeait l'actualisation de longues
/// minutes sur une carte de quelques milliers de morceaux.
#[derive(Clone, Copy)]
struct Key {
    id: u16,
    part: u16,
    /// Départage : pour l'album, le numéro de piste puis le rang par nom ; pour l'artiste et
    /// le genre, le rang par album. Pour le nom : l'ordre de la carte.
    tie: u32,
    hash: u32,
    chars: [u16; KEY_CHARS],
}

/// Rang de chaque morceau dans le dernier classement fait, indexé par numéro de morceau.
static mut RANKS: [u16; MAX_TRACKS] = [0; MAX_TRACKS];

fn ranks() -> &'static mut [u16; MAX_TRACKS] {
    unsafe { &mut *core::ptr::addr_of_mut!(RANKS) }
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
    // Version `etapes` : un blocage montre le fichier dont on lisait les étiquettes.
    trace::status("ETIQUETTES DOSSIER POS TAILLE", &[folder, entry.offset, entry.size]);
    let tags = Tags::read(entry, volume, format);
    trace::status("ECRITURE PISTE", &[*count as u32]);
    let place = TrackRef { drive, folder, offset: entry.offset };
    // Le titre des tags, ou à défaut le nom du fichier sans extension : « Truc » plutôt que
    // « 01-Truc ». L'origine montre le nom du fichier ; choix voulu.
    Track { place, name: tags.title, artist: tags.artist, album: tags.album, genre: tags.genre, number: tags.number }.write(*count);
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
        // La barre avance aussi dans les dossiers sans musique : figée, elle fait croire à
        // un blocage pendant qu'on parcourt une grosse carte.
        progress();
        // Version `etapes` : un blocage montre le dossier qu'on lisait.
        trace::status("DOSSIER S C POS PROF PISTES", &[drive as u32, folder, start, depth as u32, counts.tracks as u32]);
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

fn key_of(id: usize, part: u16, text: &Label, tie: u32) -> Key {
    let mut chars = [0; KEY_CHARS];
    for (slot, c) in chars.iter_mut().zip(text.as_slice()) {
        *slot = fold(*c);
    }
    let hash = text.as_slice().iter().fold(FNV_START, |h, c| (h ^ fold(*c) as u32).wrapping_mul(FNV_PRIME));
    Key { id: id as u16, part, tie, hash, chars }
}

/// Valeur d'un morceau dans un classement. Pour l'artiste, le `part`-ième nom du champ :
/// « Waxx, Pomme » compte pour Waxx et pour Pomme, et chacun a ses albums. Vide s'il n'y en
/// a pas autant.
fn group_text(track: &Track, order: Order, part: u16) -> Label {
    if order != Order::Artist {
        return *track.group_of(order);
    }
    let mut found = Label::EMPTY;
    let mut index = 0;
    split_artists(track.artist.as_slice(), |name| {
        if index == part {
            for c in name {
                found.push(*c);
            }
        }
        index += 1;
    });
    found
}

/// Mots qui annoncent un autre artiste, précédés d'une espace : « Waxx feat. Pomme ».
const JOINING_WORDS: [&[u8]; 4] = [b"feat.", b"featuring", b"feat", b"ft."];

/// Appelle `found` pour chaque artiste d'un champ, séparés par une virgule, un
/// point-virgule, ou « feat. », « ft. », « featuring ». Parenthèses et espaces autour sont
/// retirées. Ni « & » ni la barre oblique : « Simon & Garfunkel » et « AC/DC » restent un
/// seul groupe.
fn split_artists(text: &[u16], mut found: impl FnMut(&[u16])) {
    let mut start = 0;
    let mut at = 0;
    let emit = |from: usize, to: usize, found: &mut dyn FnMut(&[u16])| {
        let trim = |c: &u16| matches!(*c, 0x20 | 0x28 | 0x29);
        let piece = &text[from..to];
        let first = piece.iter().position(|c| !trim(c)).unwrap_or(piece.len());
        let last = piece.iter().rposition(|c| !trim(c)).map_or(first, |p| p + 1);
        if first < last {
            found(&piece[first..last]);
        }
    };
    while at < text.len() {
        let c = text[at];
        let word = if at > 0 && matches!(text[at - 1], 0x20 | 0x28) {
            JOINING_WORDS.iter().find(|w| {
                let end = at + w.len();
                end <= text.len() && text[at..end].iter().zip(w.iter()).all(|(c, b)| fold(*c) == *b as u16) && (end == text.len() || matches!(text[end], 0x20 | 0x2E))
            })
        } else {
            None
        };
        let skip = match (c, word) {
            (_, Some(w)) => w.len(),
            (0x2C | 0x3B, _) => 1,
            _ => {
                at += 1;
                continue;
            }
        };
        emit(start, at, &mut found);
        at += skip;
        start = at;
    }
    emit(start, text.len(), &mut found);
}

/// Compare deux morceaux dans un classement : la valeur du groupe, puis le rang de
/// départage (album puis nom pour un artiste ou un genre, nom pour un album). Le stockage
/// n'est relu que si deux valeurs différentes commencent pareil.
fn compare(order: Order, a: &Key, b: &Key) -> Ordering {
    let by_key = a.chars.cmp(&b.chars);
    if by_key != Ordering::Equal {
        return by_key;
    }
    if a.hash != b.hash {
        if let (Some(first), Some(second)) = (Track::read(a.id as usize), Track::read(b.id as usize)) {
            let by_text = compare_text(group_text(&first, order, a.part).as_slice(), group_text(&second, order, b.part).as_slice());
            if by_text != Ordering::Equal {
                return by_text;
            }
        }
    }
    a.tie.cmp(&b.tie)
}

/// Trie tous les morceaux, enregistre le classement et ses groupes. Renvoie leur nombre.
/// À appeler dans l'ordre nom, album, puis artiste et genre : chacun départage avec les
/// rangs laissés par le précédent.
fn classify(order: Order, count: usize, progress: &mut impl FnMut()) -> usize {
    // Chaque artiste d'un morceau y a sa ligne : d'abord le premier de chaque morceau, puis
    // les autres tant qu'il reste de la place.
    let mut used = 0;
    for part in 0..if order == Order::Artist { MAX_PARTS } else { 1 } {
        for id in 0..count {
            progress();
            if used == MAX_TRACKS {
                break;
            }
            let Some(track) = Track::read(id) else { continue };
            let text = group_text(&track, order, part);
            if part > 0 && text.is_empty() {
                continue;
            }
            let tie = match order {
                Order::Name => id as u32,
                Order::Album => (track.number as u32) << 16 | ranks()[id] as u32,
                _ => ranks()[id] as u32,
            };
            keys()[used] = key_of(id, part, &text, tie);
            used += 1;
        }
    }
    let keys = &mut keys()[..used];
    sort::sort_by(keys, |a, b| {
        progress();
        compare(order, a, b)
    });
    database::write_order(order, keys.iter().map(|k| k.id));
    if matches!(order, Order::Name | Order::Album) {
        for (rank, key) in keys.iter().enumerate() {
            ranks()[key.id as usize] = rank as u16;
        }
    }
    if order == Order::Name {
        return 0;
    }
    let mut groups = 0;
    let mut current = Group { first: 0, count: 0, name: Label::EMPTY };
    for (position, key) in keys.iter().enumerate() {
        progress();
        let Some(track) = Track::read(key.id as usize) else { continue };
        let name = group_text(&track, order, key.part);
        if position == 0 || compare_text(name.as_slice(), current.name.as_slice()) != Ordering::Equal {
            if position != 0 && groups < MAX_GROUPS {
                current.write(order, groups);
                groups += 1;
            }
            current = Group { first: position, count: 0, name };
        }
        current.count += 1;
    }
    if used != 0 && groups < MAX_GROUPS {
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
    sort::sort_by(all, |a, b| compare_text(a.name.as_slice(), b.name.as_slice()));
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
    trace::status("PARCOURS FINI PISTES LISTES", &[tracks as u32, counts.playlists as u32]);
    sort_playlists(counts.playlists);
    trace::step("TRI PAR NOM");
    classify(Order::Name, tracks, &mut progress);
    trace::step("TRI PAR ALBUM");
    let albums = classify(Order::Album, tracks, &mut progress);
    trace::step("TRI PAR ARTISTE");
    let artists = classify(Order::Artist, tracks, &mut progress);
    trace::step("TRI PAR GENRE");
    let genres = classify(Order::Genre, tracks, &mut progress);
    trace::step("EMPREINTE MEMOIRE INTERNE");
    let internal = drives.signature(Drive::Internal);
    trace::step("EMPREINTE CARTE");
    let card = drives.signature(Drive::Card);
    let header = Header { tracks, artists, albums, genres, playlists: counts.playlists, signatures: [internal, card] };
    trace::step("ENREGISTREMENT");
    header.save();
    trace::step("MEDIATHEQUE A JOUR");
    header
}
