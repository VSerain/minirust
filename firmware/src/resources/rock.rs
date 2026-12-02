//! Lecture du pack d'images d'origine (`ROCK26IMAGERES`).
//!
//! En-tête de 32 octets, puis 16 octets par image : largeur, hauteur, position,
//! taille et offset. Les pixels sont en RGB565, octet de poids fort d'abord.
//! Le pack est stocké dans notre image firmware, donc lisible sur la mémoire
//! interne, à un offset fixe choisi par `tools/pack_firmware.py`.
use super::ids::{FIRST_THEMED, IMAGES_PER_THEME, REFERENCE_THEME};
use super::Image;
use core::sync::atomic::{AtomicU32, Ordering};
use minirust_sdk::display;
use minirust_sdk::mmc::{Host, EMMC, SECTOR};

const FIRMWARE_LBA: u32 = 0x2000;
const PACK_OFFSET: u32 = 0x2A_0000;
const PACK_LBA: u32 = FIRMWARE_LBA + PACK_OFFSET / SECTOR as u32;
const MAGIC: &[u8] = b"ROCK26IMAGERES";
const HEADER_BYTES: u32 = 32;
const ENTRY_BYTES: u32 = 16;
const BYTES_PER_PIXEL: u32 = 2;
/// Différences entre deux images de bobines, calculées par `tools/pack_firmware.py`.
const REELS_POSITION: u32 = 0x1F1_0000 - PACK_OFFSET;
const REELS_MAGIC: &[u8] = b"EREE";
const REELS_TABLE: u32 = 4;
const WORD_BYTES: u32 = 4;
const ZONE_BYTES: u32 = 8;
const NOTHING_LOADED: u32 = u32::MAX;
/// Secteurs lus d'avance, d'une seule commande (8 Ko).
const AHEAD_SECTORS: usize = 16;
static mut AHEAD: [u8; AHEAD_SECTORS * SECTOR] = [0; AHEAD_SECTORS * SECTOR];
/// Premier secteur présent dans `AHEAD`.
static AHEAD_LBA: AtomicU32 = AtomicU32::new(NOTHING_LOADED);
/// Rouge pur : couleur transparente des boîtes de message d'origine.
const KEY: u16 = 0xF800;
/// Place dans le pack de chaque thème du menu : bleu et or y sont inversés.
const THEME_SLOTS: [u32; 5] = [0, 1, 2, 4, 3];

pub struct Pack {
    host: Host,
    present: bool,
    /// Thème en cours : chacun a sa propre série d'images.
    theme: u32,
    sector: [u8; SECTOR],
    /// Secteur présent dans `sector` : on relit souvent le même.
    loaded: u32,
}

/// Une image du pack.
struct Picture {
    width: u32,
    height: u32,
    size: u32,
    offset: u32,
}

fn le16(b: &[u8]) -> u32 {
    b[0] as u32 | (b[1] as u32) << 8
}

fn le32(b: &[u8]) -> u32 {
    le16(b) | le16(&b[2..]) << 16
}

impl Pack {
    pub fn open() -> Pack {
        let mut pack = Pack { host: Host { base: EMMC }, present: false, theme: REFERENCE_THEME, sector: [0; SECTOR], loaded: NOTHING_LOADED };
        pack.present = pack.load(PACK_LBA) && pack.sector.starts_with(MAGIC);
        pack
    }

    fn load(&mut self, lba: u32) -> bool {
        if lba == self.loaded {
            return true;
        }
        self.loaded = NOTHING_LOADED;
        // Les secteurs se lisent par paquets d'une seule commande : un secteur à la fois, le
        // fond plein écran (108 Ko) prenait ~280 ms sur le vrai lecteur.
        let ahead = unsafe { &mut *core::ptr::addr_of_mut!(AHEAD) };
        let first = AHEAD_LBA.load(Ordering::Relaxed);
        if lba.wrapping_sub(first) >= AHEAD_SECTORS as u32 {
            AHEAD_LBA.store(NOTHING_LOADED, Ordering::Relaxed);
            if self.host.read_blocks(lba, ahead).is_err() {
                return false;
            }
            AHEAD_LBA.store(lba, Ordering::Relaxed);
        }
        let at = (lba - AHEAD_LBA.load(Ordering::Relaxed)) as usize * SECTOR;
        self.sector.copy_from_slice(&ahead[at..at + SECTOR]);
        self.loaded = lba;
        true
    }

    /// Mot de 16 bits à `position`, qui doit être paire.
    fn half_at(&mut self, position: u32) -> Option<u32> {
        if !self.load(PACK_LBA + position / SECTOR as u32) {
            return None;
        }
        Some(le16(&self.sector[position as usize % SECTOR..]))
    }

    /// Choisit le thème, par sa place dans le menu.
    pub fn set_theme(&mut self, theme: u32) {
        self.theme = THEME_SLOTS[(theme as usize).min(THEME_SLOTS.len() - 1)];
    }

    fn picture(&mut self, image: Image) -> Option<Picture> {
        if !self.present {
            return None;
        }
        let mut id = image.stock_id();
        if id >= FIRST_THEMED {
            id = id + self.theme * IMAGES_PER_THEME - REFERENCE_THEME * IMAGES_PER_THEME;
        }
        let at = HEADER_BYTES + ENTRY_BYTES * id;
        if !self.load(PACK_LBA + at / SECTOR as u32) {
            return None;
        }
        let e = &self.sector[at as usize % SECTOR..];
        Some(Picture { width: le16(e), height: le16(&e[2..]), size: le32(&e[8..]), offset: le32(&e[12..]) })
    }

    /// Envoie `size` octets de pixels à l'écran.
    ///
    /// Les images ne sont pas alignées sur les secteurs : un pixel peut être coupé en
    /// deux, d'où l'octet gardé d'un secteur au suivant.
    fn send(&mut self, offset: u32, size: u32) -> bool {
        let mut position = offset;
        let end = offset + size;
        let mut high = None;
        while position < end {
            if !self.load(PACK_LBA + position / SECTOR as u32) {
                return false;
            }
            let first = position as usize % SECTOR;
            let count = (SECTOR - first).min((end - position) as usize);
            let mut bytes = &self.sector[first..first + count];
            if let Some(h) = high.take() {
                display::pixel((h as u16) << 8 | bytes[0] as u16);
                bytes = &bytes[1..];
            }
            for pair in bytes.chunks_exact(2) {
                display::pixel((pair[0] as u16) << 8 | pair[1] as u16);
            }
            if bytes.len() % 2 == 1 {
                high = Some(bytes[bytes.len() - 1]);
            }
            position += count as u32;
        }
        true
    }

    /// Largeur et hauteur d'une image, si elle est disponible.
    pub fn size(&mut self, image: Image) -> Option<(u16, u16)> {
        self.picture(image).map(|picture| (picture.width as u16, picture.height as u16))
    }

    /// Dessine une image à sa place. Renvoie `false` si elle n'est pas disponible.
    pub fn draw(&mut self, image: Image, x: u16, y: u16) -> bool {
        let Some(picture) = self.picture(image) else { return false };
        // Sous découpe (redessin d'une zone), seules les lignes qui la touchent sont lues :
        // un fond plein écran ne relit pas ses 108 Ko pour quelques chiffres.
        let row_bytes = picture.width * BYTES_PER_PIXEL;
        let (first, last) = display::visible_rows(y, picture.height as u16);
        if picture.size != row_bytes * picture.height || (first, last) == (0, picture.height as u16) {
            display::window(x, y, picture.width as u16, picture.height as u16);
            return self.send(picture.offset, picture.size);
        }
        if first == last {
            return true;
        }
        display::window(x, y + first, picture.width as u16, last - first);
        self.send(picture.offset + first as u32 * row_bytes, (last - first) as u32 * row_bytes)
    }

    /// Octet `position` du pack.
    fn byte_at(&mut self, position: u32) -> Option<u8> {
        if !self.load(PACK_LBA + position / SECTOR as u32) {
            return None;
        }
        Some(self.sector[position as usize % SECTOR])
    }

    /// Comme `draw`, mais les pixels rouge pur (`KEY`) laissent voir ce qu'il y a dessous.
    /// Le firmware d'origine s'en sert pour les coins arrondis de ses boîtes de message.
    /// L'écran n'accepte que des rectangles : chaque ligne part en morceaux sans ce rouge.
    pub fn draw_keyed(&mut self, image: Image, x: u16, y: u16) -> bool {
        let Some(picture) = self.picture(image) else { return false };
        let width = (picture.width as usize).min(display::WIDTH as usize);
        let mut row = [0u16; display::WIDTH as usize];
        for line in 0..picture.height {
            let start = picture.offset + line * picture.width * BYTES_PER_PIXEL;
            for (column, value) in row[..width].iter_mut().enumerate() {
                let at = start + column as u32 * BYTES_PER_PIXEL;
                let (Some(high), Some(low)) = (self.byte_at(at), self.byte_at(at + 1)) else { return false };
                *value = (high as u16) << 8 | low as u16;
            }
            let mut column = 0;
            while column < width {
                if row[column] == KEY {
                    column += 1;
                    continue;
                }
                let run = row[column..width].iter().take_while(|&&value| value != KEY).count();
                display::window(x + column as u16, y + line as u16, run as u16, 1);
                row[column..column + run].iter().for_each(|&value| display::pixel(value));
                column += run;
            }
        }
        true
    }

    /// Passe de l'image de bobines `frame` à la suivante, placée à la hauteur `screen_y`, en
    /// n'envoyant que ce qui change. Renvoie `false` si ces différences ne sont pas là.
    pub fn draw_reel_step(&mut self, frame: u32, frames: u32, screen_y: u16) -> bool {
        if !self.load(PACK_LBA + REELS_POSITION / SECTOR as u32) || !self.sector.starts_with(REELS_MAGIC) {
            return false;
        }
        let entry = (REELS_TABLE + (self.theme * frames + frame) * WORD_BYTES) as usize;
        let mut position = REELS_POSITION + le32(&self.sector[entry..]);
        let Some(zones) = self.half_at(position) else { return false };
        position += 2;
        for _ in 0..zones {
            let mut zone = [0u16; 4];
            for (i, value) in zone.iter_mut().enumerate() {
                let Some(half) = self.half_at(position + 2 * i as u32) else { return false };
                *value = half as u16;
            }
            let [x, y, width, height] = zone;
            position += ZONE_BYTES;
            display::window(x, screen_y + y, width, height);
            let size = width as u32 * height as u32 * BYTES_PER_PIXEL;
            if !self.send(position, size) {
                return false;
            }
            position += size;
        }
        true
    }

    /// Redessine une partie d'une image plein écran : c'est ainsi qu'on efface, puisque
    /// l'écran ne se relit pas.
    pub fn draw_part(&mut self, image: Image, x: u16, y: u16, width: u16, height: u16) -> bool {
        self.draw_block(image, x, y, width, height, 0)
    }

    /// Dessine les lignes `top` et suivantes d'une image placée à la hauteur `screen_y`.
    pub fn draw_block(&mut self, image: Image, x: u16, top: u16, width: u16, height: u16, screen_y: u16) -> bool {
        let Some(picture) = self.picture(image) else { return false };
        display::window(x, screen_y + top, width, height);
        for row in top as u32..(top + height) as u32 {
            let at = picture.offset + (row * picture.width + x as u32) * BYTES_PER_PIXEL;
            if !self.send(at, width as u32 * BYTES_PER_PIXEL) {
                return false;
            }
        }
        true
    }
}
