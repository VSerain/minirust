//! Textes de l'interface, tirés du firmware d'origine, dans ses 21 langues.
//!
//! Le fichier commence par le nombre de langues, puis l'emplacement de chacune. Une
//! langue est une suite d'enregistrements de taille fixe, en UTF-16. L'ordre est celui
//! de `stock/text/menus.txt`.
use minirust_sdk::mmc::{Host, EMMC, SECTOR};

const FIRMWARE_LBA: u32 = 0x2000;
const TEXT_OFFSET: u32 = 0x1AA_0000;
const TEXT_LBA: u32 = FIRMWARE_LBA + TEXT_OFFSET / SECTOR as u32;
const LANGUAGE_TABLE: u32 = 2;
const FIRST_RECORD: u32 = 0x3A;
const RECORD_BYTES: u32 = 0x102;
pub const MAX_CHARS: usize = 96;
pub const LANGUAGES: u8 = 21;
pub const LANGUAGE_FRENCH: u8 = 5;

/// Numéro d'un texte dans `stock/text/menus.txt`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Text(pub u16);

impl Text {
    /// « Mode debug » (version `etapes`) : pas dans les textes d'origine, écrit par
    /// `Context::text`.
    #[cfg(feature = "etapes")]
    pub const DEBUG_MODE: Text = Text(u16::MAX);
    pub const MUSIC_PLAYBACK: Text = Text(0);
    pub const BROWSE_FILES: Text = Text(3);
    pub const NO_CARD: Text = Text(85);
    pub const UNSUPPORTED: Text = Text(68);
    pub const DRIVE_FLASH: Text = Text(80);
    pub const DRIVE_CARD: Text = Text(82);
    pub const LIBRARY: Text = Text(88);
    pub const NOW_PLAYING: Text = Text(89);
    pub const ALL_TRACKS: Text = Text(90);
    pub const ARTISTS: Text = Text(91);
    pub const ALBUMS: Text = Text(92);
    pub const GENRES: Text = Text(93);
    pub const PLAYLISTS: Text = Text(94);
    pub const FOLDERS: Text = Text(95);
    pub const UPDATE_LIBRARY: Text = Text(98);
    pub const MUSIC_SETTINGS: Text = Text(232);
    pub const SYSTEM_SETTINGS: Text = Text(296);
}

/// Texte chargé en mémoire.
#[derive(Clone, Copy)]
pub struct Label {
    chars: [u16; MAX_CHARS],
    length: usize,
}

impl Label {
    pub const EMPTY: Label = Label { chars: [0; MAX_CHARS], length: 0 };

    /// Ajoute un caractère, s'il reste de la place.
    pub fn push(&mut self, code: u16) {
        if self.length < MAX_CHARS {
            self.chars[self.length] = code;
            self.length += 1;
        }
    }

    pub fn as_slice(&self) -> &[u16] {
        &self.chars[..self.length]
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// Fabrique un texte depuis de l'ASCII, pour ce que le firmware d'origine n'a pas.
    pub fn ascii(text: &[u8]) -> Label {
        let mut label = Label::EMPTY;
        for (slot, byte) in label.chars.iter_mut().zip(text) {
            *slot = *byte as u16;
            label.length += 1;
        }
        label
    }
}

/// Lit des octets du fichier de textes.
fn read(host: &Host, offset: u32, out: &mut [u8]) -> bool {
    let mut sector = [0u8; SECTOR];
    let mut done = 0;
    while done < out.len() {
        let at = offset + done as u32;
        if host.read(TEXT_LBA + at / SECTOR as u32, &mut sector).is_err() {
            return false;
        }
        let first = at as usize % SECTOR;
        let count = (SECTOR - first).min(out.len() - done);
        out[done..done + count].copy_from_slice(&sector[first..first + count]);
        done += count;
    }
    true
}

/// Charge un texte dans une langue. Vide si le fichier est absent de l'image.
pub fn load(text: Text, language: u8) -> Label {
    let host = Host { base: EMMC };
    let mut start = [0u8; 4];
    if !read(&host, LANGUAGE_TABLE + language as u32 * 4, &mut start) {
        return Label::EMPTY;
    }
    let at = u32::from_le_bytes(start) + FIRST_RECORD + text.0 as u32 * RECORD_BYTES;
    let mut raw = [0u8; MAX_CHARS * 2];
    if !read(&host, at, &mut raw) {
        return Label::EMPTY;
    }
    let mut label = Label::EMPTY;
    for bytes in raw.chunks_exact(2) {
        let code = u16::from_le_bytes([bytes[0], bytes[1]]);
        if code == 0 {
            break;
        }
        label.chars[label.length] = code;
        label.length += 1;
    }
    label
}
