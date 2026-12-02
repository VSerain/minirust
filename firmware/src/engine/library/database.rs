//! Base de la médiathèque, sur la mémoire interne, hors du volume de l'utilisateur.
//!
//! Tout est fait de secteurs, pour ne rien garder en mémoire :
//! - un en-tête avec le nombre de morceaux et de groupes ;
//! - un secteur par morceau ;
//! - des listes de numéros de morceaux : triée par nom, puis groupée par artiste, album
//!   et genre ;
//! - un secteur par groupe : son nom et sa place dans la liste groupée.
use crate::engine::storage::drives::{Drive, Drives};
use crate::engine::storage::layout;
use crate::resources::texts::Label;
use minirust_sdk::mmc::SECTOR;

pub const MAX_TRACKS: usize = 4096;
pub const MAX_GROUPS: usize = 1024;

/// Secteurs relatifs au début de nos données (`layout::private_base`), après les réglages.
const HEADER_LBA: u32 = 0x10;
const TRACKS_LBA: u32 = HEADER_LBA + 1;
const ORDERS_LBA: u32 = TRACKS_LBA + MAX_TRACKS as u32;
const ORDER_SECTORS: u32 = (MAX_TRACKS * 2 / SECTOR) as u32;
const GROUPS_LBA: u32 = ORDERS_LBA + 4 * ORDER_SECTORS;
/// Les listes `.m3u`, après les groupes des trois classements.
const PLAYLISTS_LBA: u32 = GROUPS_LBA + 3 * MAX_GROUPS as u32;
pub const MAX_PLAYLISTS: usize = 256;
const _: () = assert!(PLAYLISTS_LBA + MAX_PLAYLISTS as u32 <= layout::TEST_FIRST);
/// Changé quand le contenu de la base change de sens : l'ancienne est alors refaite.
const MAGIC: &[u8; 4] = b"ELI3";
const ID_BYTES: usize = 2;
const IDS_PER_SECTOR: usize = SECTOR / ID_BYTES;

const NAME_CHARS: usize = 96;
const ARTIST_CHARS: usize = 48;
const ALBUM_CHARS: usize = 48;
const GENRE_CHARS: usize = 32;
const NAME_AT: usize = 16;
const ARTIST_AT: usize = NAME_AT + NAME_CHARS * 2;
const ALBUM_AT: usize = ARTIST_AT + ARTIST_CHARS * 2;
const GENRE_AT: usize = ALBUM_AT + ALBUM_CHARS * 2;
const GROUP_NAME_AT: usize = 8;
const GROUP_NAME_CHARS: usize = 96;

/// Où trouver un fichier : le support, son dossier, et sa position dedans.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TrackRef {
    pub drive: Drive,
    pub folder: u32,
    pub offset: u32,
}

/// Un classement des morceaux.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Name,
    Artist,
    Album,
    Genre,
}

impl Order {
    /// Classement d'après son numéro enregistré.
    pub fn from_number(number: u8) -> Order {
        match number {
            1 => Order::Artist,
            2 => Order::Album,
            3 => Order::Genre,
            _ => Order::Name,
        }
    }

    fn rank(self) -> u32 {
        self as u32
    }

    /// Rang parmi les classements à groupes.
    fn group_rank(self) -> u32 {
        self as u32 - 1
    }
}

#[derive(Clone, Copy)]
pub struct Track {
    pub place: TrackRef,
    pub name: Label,
    pub artist: Label,
    pub album: Label,
    pub genre: Label,
    /// Disque × 1000 + piste, 0 si inconnu : l'ordre dans l'album.
    pub number: u16,
}

fn store(sector: &mut [u8; SECTOR], at: usize, chars: usize, text: &Label) {
    for (slot, code) in sector[at..at + chars * 2].chunks_exact_mut(2).zip(text.as_slice()) {
        slot.copy_from_slice(&code.to_le_bytes());
    }
}

fn fetch(sector: &[u8; SECTOR], at: usize, chars: usize) -> Label {
    let mut label = Label::EMPTY;
    for pair in sector[at..at + chars * 2].chunks_exact(2) {
        let code = u16::from_le_bytes([pair[0], pair[1]]);
        if code == 0 {
            break;
        }
        label.push(code);
    }
    label
}

impl Track {
    pub fn write(&self, id: usize) {
        let mut s = [0u8; SECTOR];
        s[0] = self.place.drive as u8;
        s[4..8].copy_from_slice(&self.place.folder.to_le_bytes());
        s[8..12].copy_from_slice(&self.place.offset.to_le_bytes());
        s[12..14].copy_from_slice(&self.number.to_le_bytes());
        store(&mut s, NAME_AT, NAME_CHARS, &self.name);
        store(&mut s, ARTIST_AT, ARTIST_CHARS, &self.artist);
        store(&mut s, ALBUM_AT, ALBUM_CHARS, &self.album);
        store(&mut s, GENRE_AT, GENRE_CHARS, &self.genre);
        if layout::write_private(TRACKS_LBA + id as u32, &s).is_err() {
            // Commande en échec (152 : données d'une écriture), puis 0 sans réponse, 1 délai.
            let (command, kind) = minirust_sdk::mmc::last_failure().map_or((0, 9), |(c, e)| (c, (e != minirust_sdk::mmc::Error::NoResponse) as u32));
            crate::engine::trace::status("ECRITURE EN ECHEC, PISTE CMD ERR", &[id as u32, command, kind]);
        }
    }

    pub fn read(id: usize) -> Option<Track> {
        let mut s = [0u8; SECTOR];
        layout::read_private(TRACKS_LBA + id as u32, &mut s).ok()?;
        let word = |at: usize| u32::from_le_bytes([s[at], s[at + 1], s[at + 2], s[at + 3]]);
        Some(Track {
            place: TrackRef {
                drive: if s[0] == Drive::Card as u8 { Drive::Card } else { Drive::Internal },
                folder: word(4),
                offset: word(8),
            },
            name: fetch(&s, NAME_AT, NAME_CHARS),
            artist: fetch(&s, ARTIST_AT, ARTIST_CHARS),
            album: fetch(&s, ALBUM_AT, ALBUM_CHARS),
            genre: fetch(&s, GENRE_AT, GENRE_CHARS),
            number: u16::from_le_bytes([s[12], s[13]]),
        })
    }

    /// Valeur de ce morceau pour un classement.
    pub fn group_of(&self, order: Order) -> &Label {
        match order {
            Order::Name => &self.name,
            Order::Artist => &self.artist,
            Order::Album => &self.album,
            Order::Genre => &self.genre,
        }
    }
}

/// Un artiste, un album ou un genre : une tranche de la liste groupée.
#[derive(Clone, Copy)]
pub struct Group {
    pub first: usize,
    pub count: usize,
    pub name: Label,
}

impl Group {
    fn lba(order: Order, index: usize) -> u32 {
        GROUPS_LBA + order.group_rank() * MAX_GROUPS as u32 + index as u32
    }

    pub fn write(&self, order: Order, index: usize) {
        let mut s = [0u8; SECTOR];
        s[0..2].copy_from_slice(&(self.first as u16).to_le_bytes());
        s[2..4].copy_from_slice(&(self.count as u16).to_le_bytes());
        store(&mut s, GROUP_NAME_AT, GROUP_NAME_CHARS, &self.name);
        let _ = layout::write_private(Group::lba(order, index), &s);
    }

    pub fn read(order: Order, index: usize) -> Option<Group> {
        let mut s = [0u8; SECTOR];
        layout::read_private(Group::lba(order, index), &mut s).ok()?;
        Some(Group {
            first: u16::from_le_bytes([s[0], s[1]]) as usize,
            count: u16::from_le_bytes([s[2], s[3]]) as usize,
            name: fetch(&s, GROUP_NAME_AT, GROUP_NAME_CHARS),
        })
    }
}

/// Une liste `.m3u` trouvée pendant la mise à jour : où est le fichier, et son nom.
#[derive(Clone, Copy)]
pub struct Playlist {
    pub place: TrackRef,
    pub name: Label,
}

impl Playlist {
    pub fn write(&self, index: usize) {
        let mut s = [0u8; SECTOR];
        s[0] = self.place.drive as u8;
        s[4..8].copy_from_slice(&self.place.folder.to_le_bytes());
        s[8..12].copy_from_slice(&self.place.offset.to_le_bytes());
        store(&mut s, NAME_AT, NAME_CHARS, &self.name);
        let _ = layout::write_private(PLAYLISTS_LBA + index as u32, &s);
    }

    pub fn read(index: usize) -> Option<Playlist> {
        let mut s = [0u8; SECTOR];
        layout::read_private(PLAYLISTS_LBA + index as u32, &mut s).ok()?;
        let word = |at: usize| u32::from_le_bytes([s[at], s[at + 1], s[at + 2], s[at + 3]]);
        let drive = if s[0] == Drive::Card as u8 { Drive::Card } else { Drive::Internal };
        Some(Playlist { place: TrackRef { drive, folder: word(4), offset: word(8) }, name: fetch(&s, NAME_AT, NAME_CHARS) })
    }
}

/// Numéro du morceau rangé à `position` dans un classement.
pub fn track_at(order: Order, position: usize) -> Option<usize> {
    let mut s = [0u8; SECTOR];
    let lba = ORDERS_LBA + order.rank() * ORDER_SECTORS + (position / IDS_PER_SECTOR) as u32;
    layout::read_private(lba, &mut s).ok()?;
    let at = position % IDS_PER_SECTOR * ID_BYTES;
    Some(u16::from_le_bytes([s[at], s[at + 1]]) as usize)
}

/// Enregistre un classement complet.
pub fn write_order(order: Order, ids: impl Iterator<Item = u16>) {
    let mut s = [0u8; SECTOR];
    let mut lba = ORDERS_LBA + order.rank() * ORDER_SECTORS;
    let mut filled = 0;
    for id in ids {
        s[filled * ID_BYTES..(filled + 1) * ID_BYTES].copy_from_slice(&id.to_le_bytes());
        filled += 1;
        if filled == IDS_PER_SECTOR {
            let _ = layout::write_private(lba, &s);
            lba += 1;
            filled = 0;
        }
    }
    if filled != 0 {
        let _ = layout::write_private(lba, &s);
    }
}

/// En-tête : le nombre de morceaux, et de groupes pour chaque classement.
#[derive(Clone, Copy, Default)]
pub struct Header {
    pub tracks: usize,
    pub artists: usize,
    pub albums: usize,
    pub genres: usize,
    /// Listes `.m3u`. Une base plus ancienne a zéro à cet endroit.
    pub playlists: usize,
    /// Empreinte de chaque support au moment de la mise à jour. Zéro s'il était absent.
    pub signatures: [u32; 2],
}

impl Header {
    pub fn load() -> Header {
        let mut s = [0u8; SECTOR];
        if layout::read_private(HEADER_LBA, &mut s).is_err() || &s[..4] != MAGIC {
            return Header::default();
        }
        let half = |at: usize| u16::from_le_bytes([s[at], s[at + 1]]) as usize;
        let word = |at: usize| u32::from_le_bytes([s[at], s[at + 1], s[at + 2], s[at + 3]]);
        Header { tracks: half(4), artists: half(6), albums: half(8), genres: half(10), playlists: half(20), signatures: [word(12), word(16)] }
    }

    /// Vrai si le contenu d'un support a changé depuis la mise à jour. Une carte retirée
    /// compte aussi (empreinte 0) : ses morceaux, devenus injouables, quittent la médiathèque.
    pub fn is_outdated(&self, drives: &mut Drives) -> bool {
        [Drive::Internal, Drive::Card].into_iter().any(|drive| self.signatures[drive as usize] != drives.signature(drive))
    }

    pub fn save(&self) {
        let mut s = [0u8; SECTOR];
        s[..4].copy_from_slice(MAGIC);
        for (at, value) in [(4, self.tracks), (6, self.artists), (8, self.albums), (10, self.genres), (20, self.playlists)] {
            s[at..at + 2].copy_from_slice(&(value as u16).to_le_bytes());
        }
        s[12..16].copy_from_slice(&self.signatures[0].to_le_bytes());
        s[16..20].copy_from_slice(&self.signatures[1].to_le_bytes());
        let _ = layout::write_private(HEADER_LBA, &s);
    }

    pub fn groups(&self, order: Order) -> usize {
        match order {
            Order::Name => 0,
            Order::Artist => self.artists,
            Order::Album => self.albums,
            Order::Genre => self.genres,
        }
    }
}
