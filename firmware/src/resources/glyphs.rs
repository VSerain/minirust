//! Caractères des polices d'origine, rangés par numéro Unicode.
//!
//! La police normale fait 33 octets par caractère : 16 lignes de 16 bits, puis la
//! largeur. La petite en fait 32 : 12 lignes, puis la largeur au 25e octet. Elles sont
//! lues sur la mémoire interne, avec un petit cache car un écran réutilise sans cesse
//! les mêmes caractères.
use super::console_font;
use minirust_sdk::mmc::{Host, EMMC, SECTOR};

const FIRMWARE_LBA: u32 = 0x2000;
const UI_LBA: u32 = FIRMWARE_LBA + 0x188_0000 / SECTOR as u32;
const SMALL_LBA: u32 = FIRMWARE_LBA + 0x1D0_0000 / SECTOR as u32;
const UI_STRIDE: u32 = 33;
const SMALL_STRIDE: u32 = 32;
const UI_WIDTH_AT: usize = 32;
const SMALL_WIDTH_AT: usize = 24;
/// Hauteur d'une ligne de la police de l'interface, en pixels.
pub const ROWS: usize = 16;
/// Hauteur d'une ligne de la petite police, en pixels.
pub const SMALL_ROWS: usize = 12;
const WIDTH_MASK: u8 = 0x1F;
const CACHE_SLOTS: usize = 256;
/// Largeur d'une espace, le seul caractère dont le fichier ne dit rien d'utile.
const UI_SPACE_WIDTH: u8 = 8;
const SMALL_SPACE_WIDTH: u8 = 6;
const SPACE: u16 = 0x20;
/// Signature : les lignes du caractère « A », absent si la police manque.
const PROBE: u16 = 0x41;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Ui,
    Small,
}

#[derive(Clone, Copy)]
pub struct Glyph {
    pub width: u8,
    pub rows: [u16; ROWS],
}

#[derive(Clone, Copy)]
struct Slot {
    font: Font,
    code: u16,
    glyph: Glyph,
}

const EMPTY: Slot = Slot { font: Font::Ui, code: 0, glyph: Glyph { width: 0, rows: [0; ROWS] } };

static mut CACHE: [Slot; CACHE_SLOTS] = [EMPTY; CACHE_SLOTS];
static mut AVAILABLE: Option<bool> = None;

fn read(font: Font, code: u16) -> Option<Glyph> {
    let (first_lba, stride, width_at, rows, space) = match font {
        Font::Ui => (UI_LBA, UI_STRIDE, UI_WIDTH_AT, ROWS, UI_SPACE_WIDTH),
        Font::Small => (SMALL_LBA, SMALL_STRIDE, SMALL_WIDTH_AT, SMALL_ROWS, SMALL_SPACE_WIDTH),
    };
    let host = Host { base: EMMC };
    let at = code as u32 * stride;
    let mut raw = [0u8; 2 * SECTOR];
    let first = first_lba + at / SECTOR as u32;
    let (low, high) = raw.split_at_mut(SECTOR);
    host.read(first, low.try_into().ok()?).ok()?;
    host.read(first + 1, high.try_into().ok()?).ok()?;
    let data = &raw[at as usize % SECTOR..];
    let mut glyph = Glyph { width: data[width_at] & WIDTH_MASK, rows: [0; ROWS] };
    for (row, bytes) in glyph.rows.iter_mut().take(rows).zip(data.chunks_exact(2)) {
        *row = (bytes[0] as u16) << 8 | bytes[1] as u16;
    }
    if code == SPACE {
        glyph.width = space;
    }
    Some(glyph)
}

fn available() -> bool {
    let known = unsafe { *core::ptr::addr_of!(AVAILABLE) };
    known.unwrap_or_else(|| {
        let found = read(Font::Ui, PROBE).map_or(false, |g| g.rows.iter().any(|r| *r != 0));
        unsafe { *core::ptr::addr_of_mut!(AVAILABLE) = Some(found) };
        found
    })
}

/// Hauteur où la police de secours pose ses caractères dans la ligne de 16 pixels.
const FALLBACK_TOP: usize = 5;

/// Secours si la police d'origine manque dans la flash : la petite police de la console de
/// démarrage, déjà dans le code (5×7, majuscules). Une police complète intégrée pesait 7 Ko
/// pour un cas qui n'arrive pas avec nos images, qui portent toujours la police d'origine.
fn fallback(code: u16) -> Glyph {
    let columns = console_font::glyph(if code < 0x80 { code as u8 } else { b'?' });
    let mut rows = [0u16; ROWS];
    for (column, bits) in columns.iter().enumerate() {
        for row in 0..console_font::GLYPH_HEIGHT as usize {
            if bits >> row & 1 != 0 {
                rows[FALLBACK_TOP + row] |= 0x8000 >> column;
            }
        }
    }
    Glyph { width: console_font::ADVANCE as u8, rows }
}

/// Dessin d'un caractère. S'il n'existe pas dans la police, il reste vide.
pub fn glyph(font: Font, code: u16) -> Glyph {
    if !available() {
        return fallback(code);
    }
    let slot_index = (code as usize + font as usize * (CACHE_SLOTS / 2)) % CACHE_SLOTS;
    let slot = unsafe { &mut (*core::ptr::addr_of_mut!(CACHE))[slot_index] };
    if slot.code != code || slot.font != font || slot.glyph.width == 0 {
        if let Some(glyph) = read(font, code) {
            *slot = Slot { font, code, glyph };
        }
    }
    slot.glyph
}
