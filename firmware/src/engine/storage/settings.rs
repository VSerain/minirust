//! Réglages sauvegardés dans un secteur réservé de la mémoire interne.
//!
//! Ce secteur est hors du volume utilisateur. Une signature permet de savoir s'il a
//! déjà été écrit : sinon, on part des valeurs par défaut.
use crate::engine::time::DEFAULT_SECONDS;
use super::drives::Drive;
use super::layout;
use crate::resources::texts::{self, Label};
use minirust_sdk::mmc::SECTOR;

/// Secteur des réglages, dans nos données (`layout`).
const LBA: u32 = 0;
const MAGIC: &[u8; 4] = b"ERST";
const DEFAULT_VOLUME: u8 = 30;
pub const MAX_VOLUME: u8 = 120;
pub const MAX_BALANCE: i8 = 12;
const NO_TRACK: u8 = 0;
const TRACK_INTERNAL: u8 = 1;
const TRACK_CARD: u8 = 2;

/// D'où vient la file de lecture : c'est là qu'on revient, et ce qu'on rejoue à la reprise.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Les fichiers audio d'un dossier.
    Folder,
    /// Une tranche d'un classement de la médiathèque : un album, un artiste, tout.
    Tracks { order: u8, first: u16, count: u16 },
    /// Une liste `.m3u`, désignée comme un morceau : son dossier et sa position dedans.
    Playlist { folder: u32, offset: u32 },
}

#[derive(Clone, Copy)]
/// Dernier appareil Bluetooth connecté, rappelé au démarrage.
pub struct Paired {
    pub address: [u8; 6],
    pub name: Label,
}

#[derive(Clone, Copy, PartialEq, Eq)]
/// Dernier morceau lancé, pour le reprendre depuis l'onglet Lecture.
pub struct LastTrack {
    pub drive: Drive,
    /// Emplacement du dossier, et position du morceau dedans.
    pub folder: u32,
    pub offset: u32,
    /// Où en était la lecture, pour reprendre au même endroit après l'extinction.
    pub position_ms: u32,
    /// D'où venait la file, et le rang du morceau dedans.
    pub origin: Origin,
    pub rank: u16,
}

/// Réglages à choix multiple, dans l'ordre où ils sont sauvegardés.
/// Certains attendent encore leur écran, d'où l'autorisation de ne pas les utiliser.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    CoverArt,
    VolumeLimit,
    Repeat,
    NextFolder,
    Equalizer,
    Filter,
    Gain,
    KeyMode,
    VolumeKeys,
    Lyrics,
    Bluetooth,
    ScreenOff,
    Brightness,
    AutoOff,
    PowerSave,
    ScreenSaver,
    ClockShown,
    Theme,
}

const CHOICES: usize = 18;
const CHOICES_AT: usize = 16;
const POSITION_AT: usize = 40;
const RANK_AT: usize = 44;
const ORIGIN_AT: usize = 46;
const CLOCK_AT: usize = 56;
const PAIRED_AT: usize = 60;
const PAIRED_NAME_CHARS: usize = 48;
/// Après l'appareil appairé, qui finit avant l'octet 163.
const CUSTOM_EQ_AT: usize = 200;
/// Bandes de l'égaliseur personnalisé.
pub const EQ_BANDS: usize = 5;
const ORIGIN_FOLDER: u8 = 0;
const ORIGIN_TRACKS: u8 = 1;
/// 2 désignait les favoris, retirés : un ancien réglage qui la porte repart du dossier.
const ORIGIN_PLAYLIST: u8 = 3;
/// Valeurs par défaut, relevées sur le firmware d'origine quand elles sont connues.
const DEFAULT_CHOICES: [u8; CHOICES] = [1, 0, 2, 0, 0, 0, 1, 0, 0, 0, 0, 1, 2, 0, 2, 0, 0, 1];

#[derive(Clone, Copy)]
pub struct Settings {
    /// Niveau de volume : un niveau vaut un pas de registre du DAC, soit 0,5 dB.
    pub volume: u8,
    /// Négatif : vers la gauche. Positif : vers la droite.
    pub balance: i8,
    /// Langue de l'interface, au sens de `resources::texts`.
    pub language: u8,
    pub last_track: Option<LastTrack>,
    /// Heure enregistrée, en secondes depuis le 1er janvier 2000.
    pub clock_seconds: u32,
    pub paired: Option<Paired>,
    /// Égaliseur personnalisé : gain de chaque bande en dB, de 100 Hz à 10 kHz.
    pub custom_eq: [i8; EQ_BANDS],
    choices: [u8; CHOICES],
}

/// Un ancien secteur a des zéros à cet endroit : toutes les bandes à 0 dB, la valeur d'usine.
fn read_custom_eq(s: &[u8; SECTOR]) -> [i8; EQ_BANDS] {
    let mut bands = [0; EQ_BANDS];
    for (band, &byte) in bands.iter_mut().zip(&s[CUSTOM_EQ_AT..CUSTOM_EQ_AT + EQ_BANDS]) {
        *band = byte as i8;
    }
    bands
}

fn read_paired(s: &[u8; SECTOR]) -> Option<Paired> {
    let length = s[PAIRED_AT] as usize;
    if length == 0 {
        return None;
    }
    let mut address = [0; 6];
    address.copy_from_slice(&s[PAIRED_AT + 1..PAIRED_AT + 7]);
    let mut name = Label::EMPTY;
    for index in 0..(length - 1).min(PAIRED_NAME_CHARS) {
        let at = PAIRED_AT + 7 + index * 2;
        name.push(u16::from_le_bytes([s[at], s[at + 1]]));
    }
    Some(Paired { address, name })
}

/// La longueur enregistrée compte un de plus que le nom : zéro veut dire aucun appareil.
fn write_paired(s: &mut [u8; SECTOR], paired: Option<Paired>) {
    let Some(paired) = paired else { return };
    let name = paired.name.as_slice();
    let length = name.len().min(PAIRED_NAME_CHARS);
    s[PAIRED_AT] = length as u8 + 1;
    s[PAIRED_AT + 1..PAIRED_AT + 7].copy_from_slice(&paired.address);
    for (index, c) in name[..length].iter().enumerate() {
        let at = PAIRED_AT + 7 + index * 2;
        s[at..at + 2].copy_from_slice(&c.to_le_bytes());
    }
}

fn read_origin(s: &[u8; SECTOR]) -> Origin {
    let half = |at: usize| u16::from_le_bytes([s[at], s[at + 1]]);
    let word = |at: usize| u32::from_le_bytes([s[at], s[at + 1], s[at + 2], s[at + 3]]);
    match s[ORIGIN_AT] {
        ORIGIN_TRACKS => Origin::Tracks { order: s[ORIGIN_AT + 1], first: half(ORIGIN_AT + 2), count: half(ORIGIN_AT + 4) },
        ORIGIN_PLAYLIST => Origin::Playlist { folder: word(ORIGIN_AT + 2), offset: word(ORIGIN_AT + 6) },
        _ => Origin::Folder,
    }
}

fn write_origin(s: &mut [u8; SECTOR], origin: Origin) {
    match origin {
        Origin::Folder => s[ORIGIN_AT] = ORIGIN_FOLDER,
        Origin::Tracks { order, first, count } => {
            s[ORIGIN_AT] = ORIGIN_TRACKS;
            s[ORIGIN_AT + 1] = order;
            s[ORIGIN_AT + 2..ORIGIN_AT + 4].copy_from_slice(&first.to_le_bytes());
            s[ORIGIN_AT + 4..ORIGIN_AT + 6].copy_from_slice(&count.to_le_bytes());
        }
        Origin::Playlist { folder, offset } => {
            s[ORIGIN_AT] = ORIGIN_PLAYLIST;
            s[ORIGIN_AT + 2..ORIGIN_AT + 6].copy_from_slice(&folder.to_le_bytes());
            s[ORIGIN_AT + 6..ORIGIN_AT + 10].copy_from_slice(&offset.to_le_bytes());
        }
    }
}

impl Settings {
    pub fn load() -> Settings {
        let mut s = [0u8; SECTOR];
        if layout::read_private(LBA, &mut s).is_ok() && &s[..4] == MAGIC {
            let drive = match s[6] {
                TRACK_INTERNAL => Some(Drive::Internal),
                TRACK_CARD => Some(Drive::Card),
                _ => None,
            };
            let last_track = drive.map(|drive| LastTrack {
                drive,
                folder: u32::from_le_bytes([s[8], s[9], s[10], s[11]]),
                offset: u32::from_le_bytes([s[12], s[13], s[14], s[15]]),
                position_ms: u32::from_le_bytes([s[POSITION_AT], s[POSITION_AT + 1], s[POSITION_AT + 2], s[POSITION_AT + 3]]),
                origin: read_origin(&s),
                rank: u16::from_le_bytes([s[RANK_AT], s[RANK_AT + 1]]),
            });
            return Settings {
                volume: s[4].min(MAX_VOLUME),
                balance: (s[5] as i8).clamp(-MAX_BALANCE, MAX_BALANCE),
                language: texts::language_from_saved(s[7]),
                last_track,
                clock_seconds: match u32::from_le_bytes([s[CLOCK_AT], s[CLOCK_AT + 1], s[CLOCK_AT + 2], s[CLOCK_AT + 3]]) {
                    0 => DEFAULT_SECONDS,
                    seconds => seconds,
                },
                paired: read_paired(&s),
                custom_eq: read_custom_eq(&s),
                choices: s[CHOICES_AT..CHOICES_AT + CHOICES].try_into().unwrap_or(DEFAULT_CHOICES),
            };
        }
        Settings { volume: DEFAULT_VOLUME, balance: 0, language: texts::LANGUAGE_FRENCH, last_track: None, clock_seconds: DEFAULT_SECONDS, paired: None, custom_eq: [0; EQ_BANDS], choices: DEFAULT_CHOICES }
    }

    /// Remet tout à zéro, sauf l'heure.
    pub fn restore_defaults(&mut self) {
        *self = Settings {
            volume: DEFAULT_VOLUME,
            balance: 0,
            language: self.language,
            last_track: None,
            clock_seconds: self.clock_seconds,
            paired: None,
            custom_eq: [0; EQ_BANDS],
            choices: DEFAULT_CHOICES,
        };
    }

    pub fn get(&self, choice: Choice) -> usize {
        self.choices[choice as usize] as usize
    }

    pub fn set(&mut self, choice: Choice, value: usize) {
        self.choices[choice as usize] = value as u8;
    }

    /// Volume le plus fort permis. Enregistré comme un écart à `MAX_VOLUME` : zéro, la valeur
    /// par défaut, ne limite rien.
    pub fn volume_limit(&self) -> u8 {
        MAX_VOLUME.saturating_sub(self.choices[Choice::VolumeLimit as usize])
    }

    pub fn set_volume_limit(&mut self, limit: u8) {
        self.choices[Choice::VolumeLimit as usize] = MAX_VOLUME - limit.min(MAX_VOLUME);
        self.volume = self.volume.min(limit);
    }

    pub fn save(&self) {
        let mut s = [0u8; SECTOR];
        s[..4].copy_from_slice(MAGIC);
        s[4] = self.volume;
        s[5] = self.balance as u8;
        s[7] = self.language;
        s[6] = NO_TRACK;
        if let Some(track) = self.last_track {
            s[6] = if track.drive == Drive::Internal { TRACK_INTERNAL } else { TRACK_CARD };
            s[8..12].copy_from_slice(&track.folder.to_le_bytes());
            s[12..16].copy_from_slice(&track.offset.to_le_bytes());
            s[POSITION_AT..POSITION_AT + 4].copy_from_slice(&track.position_ms.to_le_bytes());
            s[RANK_AT..RANK_AT + 2].copy_from_slice(&track.rank.to_le_bytes());
            write_origin(&mut s, track.origin);
        }
        s[CHOICES_AT..CHOICES_AT + CHOICES].copy_from_slice(&self.choices);
        s[CLOCK_AT..CLOCK_AT + 4].copy_from_slice(&self.clock_seconds.to_le_bytes());
        write_paired(&mut s, self.paired);
        for (at, band) in self.custom_eq.iter().enumerate() {
            s[CUSTOM_EQ_AT + at] = *band as u8;
        }
        let _ = layout::write_private(LBA, &s);
    }

    /// Atténuation DAC : niveau 30 = 0x5F et niveau 15 = 0x6E sur le firmware d'origine.
    pub fn attenuation(&self) -> u8 {
        125 - self.volume
    }
}
