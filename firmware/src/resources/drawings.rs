//! Dessins de l'interface, faits par le code : chaque image est une courte liste de formes
//! (aplats, rectangles arrondis, disques, icônes en points, texte dans nos polices).
//!
//! Base volontairement simple, en attendant la refonte de l'interface : un seul thème
//! sombre, des icônes monochromes. Chaque image garde la taille de celle du firmware
//! d'origine qu'elle remplace, pour que la mise en page des écrans reste juste. Ce qu'une
//! forme ne couvre pas reste transparent : une icône se pose sur la ligne déjà dessinée.
use super::glyphs::{self, Font};
use super::texts::{self, LANGUAGE_ENGLISH};
use super::Image;
use minirust_sdk::display::rgb;

/// Fond des écrans et de la barre du haut.
pub const BG: u16 = rgb(14, 16, 18);
/// Panneaux des listes.
pub const PANEL: u16 = rgb(30, 33, 37);
/// Barre de sélection des listes.
pub const SELECTION: u16 = rgb(58, 63, 70);
pub const ACCENT: u16 = rgb(255, 255, 255);
pub const MUTED: u16 = rgb(140, 146, 156);
/// Traits discrets : graduations éteintes, rails.
const LINE: u16 = rgb(62, 67, 74);
/// Couleur vive : choix en cours, curseur en réglage.
pub const HOT: u16 = rgb(235, 96, 70);
const DIALOG: u16 = rgb(44, 48, 53);
const BUTTON: u16 = rgb(26, 28, 31);
const LOW: u16 = rgb(230, 60, 50);
const CHARGING: u16 = rgb(90, 200, 90);
const BADGE_SQ: u16 = rgb(130, 100, 220);
const BADGE_HR: u16 = rgb(235, 175, 35);

const MAX_OPS: usize = 24;

#[derive(Clone, Copy)]
enum Shape {
    Fill,
    /// Rectangle aux coins arrondis de ce rayon.
    Round(u8),
    /// Contour de cette épaisseur, coins de ce rayon.
    Outline(u8, u8),
    /// Disque inscrit dans le carré.
    Disc,
    /// Anneau de cette épaisseur.
    Ring(u8),
    /// Points (voir `bits`), agrandis de ce facteur.
    Art(&'static [u16], u8),
    /// Texte dans une police, agrandi de ce facteur. Le haut de l'opération est le haut de
    /// la ligne de la police.
    Text(Font, u8, &'static str),
    /// Triangle pointe en bas.
    TriangleDown,
    /// Graduations éteintes de l'écran de volume.
    Ticks,
}

#[derive(Clone, Copy)]
struct Op {
    x: i16,
    y: i16,
    w: u16,
    h: u16,
    color: u16,
    shape: Shape,
}

pub struct Drawing {
    pub width: u16,
    pub height: u16,
    ops: [Op; MAX_OPS],
    len: usize,
}

const NO_OP: Op = Op { x: 0, y: 0, w: 0, h: 0, color: 0, shape: Shape::Fill };

impl Drawing {
    fn new(width: u16, height: u16) -> Drawing {
        Drawing { width, height, ops: [NO_OP; MAX_OPS], len: 0 }
    }

    #[inline(never)]
    fn push(&mut self, op: Op) -> &mut Drawing {
        if self.len < MAX_OPS {
            self.ops[self.len] = op;
            self.len += 1;
        }
        self
    }

    #[inline(never)]
    fn shape(&mut self, x: i16, y: i16, w: u16, h: u16, color: u16, shape: Shape) -> &mut Drawing {
        self.push(Op { x, y, w, h, color, shape })
    }

    fn fill(&mut self, color: u16) -> &mut Drawing {
        let (w, h) = (self.width, self.height);
        self.shape(0, 0, w, h, color, Shape::Fill)
    }

    #[inline(never)]
    fn round(&mut self, x: i16, y: i16, w: u16, h: u16, radius: u8, color: u16) -> &mut Drawing {
        self.shape(x, y, w, h, color, Shape::Round(radius))
    }

    /// Points `art` (agrandis de `scale`), centrés dans l'image.
    #[inline(never)]
    fn art_centered(&mut self, art: &'static [u16], scale: u8, color: u16) -> &mut Drawing {
        let (w, h) = art_size(art, scale);
        let (x, y) = ((self.width as i16 - w as i16) / 2, (self.height as i16 - h as i16) / 2);
        self.shape(x, y, w, h, color, Shape::Art(art, scale))
    }

    #[inline(never)]
    fn art(&mut self, x: i16, y: i16, art: &'static [u16], scale: u8, color: u16) -> &mut Drawing {
        let (w, h) = art_size(art, scale);
        self.shape(x, y, w, h, color, Shape::Art(art, scale))
    }

    #[inline(never)]
    fn text(&mut self, x: i16, y: i16, font: Font, scale: u8, text: &'static str, color: u16) -> &mut Drawing {
        let w = text_width(font, text) * scale as u16;
        self.shape(x, y, w, glyphs::ROWS as u16 * scale as u16, color, Shape::Text(font, scale, text))
    }

    /// Texte centré sur `center_x` ; `y` est le haut de la ligne de la police.
    #[inline(never)]
    fn text_centered(&mut self, center_x: i16, y: i16, font: Font, scale: u8, text: &'static str, color: u16) -> &mut Drawing {
        let w = text_width(font, text) * scale as u16;
        self.text(center_x - w as i16 / 2, y, font, scale, text, color)
    }

    /// Haut-parleur de la barre du haut, commun à tous les fonds.
    fn status_bar(&mut self) -> &mut Drawing {
        self.art(5, 5, SPEAKER, 1, MUTED)
    }

    /// Vrai si la première forme couvre toute l'image : le dessin peut partir d'un bloc.
    pub fn opaque(&self) -> bool {
        self.len > 0
            && matches!(self.ops[0].shape, Shape::Fill)
            && self.ops[0].x <= 0
            && self.ops[0].y <= 0
            && self.ops[0].w >= self.width
            && self.ops[0].h >= self.height
    }

    /// Peint la ligne `y` de l'image, colonnes `[x0, x0 + row.len())`. `set` dit quels
    /// pixels sont couverts : les autres restent transparents.
    pub fn paint_row(&self, y: i16, x0: i16, row: &mut [u16], set: &mut [bool]) {
        let x1 = x0 + row.len() as i16;
        let mut span = |from: i16, to: i16, color: u16| {
            let (from, to) = (from.max(x0), to.min(x1));
            for x in from..to {
                row[(x - x0) as usize] = color;
                set[(x - x0) as usize] = true;
            }
        };
        for op in &self.ops[..self.len] {
            if y < op.y || y >= op.y + op.h as i16 {
                continue;
            }
            let (ly, w, h) = (y - op.y, op.w as i16, op.h as i16);
            match op.shape {
                Shape::Fill => span(op.x, op.x + w, op.color),
                Shape::Round(r) => {
                    let inset = round_inset(r as i16, ly, h);
                    span(op.x + inset, op.x + w - inset, op.color);
                }
                Shape::Outline(r, t) => {
                    let (r, t) = (r as i16, t as i16);
                    let outer = round_inset(r, ly, h);
                    if ly < t || ly >= h - t {
                        span(op.x + outer, op.x + w - outer, op.color);
                    } else {
                        let inner = round_inset((r - t).max(0), ly - t, h - 2 * t);
                        span(op.x + outer, op.x + t + inner, op.color);
                        span(op.x + w - t - inner, op.x + w - outer, op.color);
                    }
                }
                Shape::Disc => {
                    if let Some((a, b)) = disc_span(w, ly) {
                        span(op.x + a, op.x + b, op.color);
                    }
                }
                Shape::Ring(t) => {
                    let t = t as i16;
                    if let Some((a, b)) = disc_span(w, ly) {
                        match (ly >= t && ly < w - t).then(|| disc_span(w - 2 * t, ly - t)).flatten() {
                            Some((c, d)) => {
                                span(op.x + a, op.x + t + c, op.color);
                                span(op.x + t + d, op.x + b, op.color);
                            }
                            None => span(op.x + a, op.x + b, op.color),
                        }
                    }
                }
                Shape::Art(art, scale) => {
                    let scale = scale as i16;
                    let Some(&bits) = art.get((ly / scale) as usize) else { continue };
                    for column in 0..16i16 {
                        if bits >> (15 - column) as u16 & 1 != 0 {
                            let x = op.x + column * scale;
                            span(x, x + scale, op.color);
                        }
                    }
                }
                Shape::Text(font, scale, text) => {
                    let scale = scale as i16;
                    let line = (ly / scale) as usize;
                    if line >= glyphs::ROWS {
                        continue;
                    }
                    let mut x = op.x;
                    for c in text.chars() {
                        let glyph = glyphs::glyph(font, c as u16);
                        let bits = glyph.rows[line];
                        for column in 0..16i16 {
                            if bits >> (15 - column) as u16 & 1 != 0 {
                                let at = x + column * scale;
                                span(at, at + scale, op.color);
                            }
                        }
                        x += glyph.width as i16 * scale;
                    }
                }
                Shape::TriangleDown => {
                    let inset = ly * w / (2 * h);
                    span(op.x + inset, op.x + w - inset, op.color);
                }
                Shape::Ticks => {
                    for tick in 0..TICK_COUNT {
                        let x = op.x + tick * TICK_STEP;
                        // Une graduation sur deux est haute : même alternance que celles
                        // qu'allume `volume_gauge`.
                        if tick % 2 == 0 || ly >= TALL_TICK - SHORT_TICK {
                            span(x, x + TICK_WIDTH, op.color);
                        }
                    }
                }
            }
        }
    }
}

const TICK_COUNT: i16 = 60;
const TICK_STEP: i16 = 4;
const TICK_WIDTH: i16 = 2;
const TALL_TICK: i16 = 9;
const SHORT_TICK: i16 = 6;

/// Retrait de la ligne `ly` d'un rectangle arrondi de hauteur `h`.
fn round_inset(r: i16, ly: i16, h: i16) -> i16 {
    let d = if ly < r {
        r - 1 - ly
    } else if ly >= h - r {
        ly - (h - r)
    } else {
        return 0;
    };
    r - isqrt((r * r - d * d).max(0) as u32) as i16
}

/// Colonnes `[a, b)` de la ligne `ly` d'un disque de diamètre `d`.
fn disc_span(d: i16, ly: i16) -> Option<(i16, i16)> {
    // En demi-pixels : centre en `d`, rayon `d`.
    let dy = 2 * ly + 1 - d;
    if dy.abs() >= d {
        return None;
    }
    let half = isqrt((d as i32 * d as i32 - dy as i32 * dy as i32) as u32) as i16;
    Some(((d - half + 1) / 2, (d + half + 1) / 2))
}

fn isqrt(value: u32) -> u32 {
    let mut root = 0u32;
    while (root + 1) * (root + 1) <= value {
        root += 1;
    }
    root
}

fn art_size(art: &[u16], scale: u8) -> (u16, u16) {
    let used = art.iter().fold(0, |used, line| used | line);
    let width = if used == 0 { 0 } else { 16 - used.trailing_zeros() as u16 };
    (width * scale as u16, art.len() as u16 * scale as u16)
}

/// Icône écrite en points (`#` allumé), rangée en bits : 16 colonnes au plus, la première
/// dans le bit de poids fort.
const fn bits<const N: usize>(art: [&str; N]) -> [u16; N] {
    let mut out = [0u16; N];
    let mut row = 0;
    while row < N {
        let line = art[row].as_bytes();
        let mut column = 0;
        while column < line.len() && column < 16 {
            if line[column] == b'#' {
                out[row] |= 0x8000 >> column;
            }
            column += 1;
        }
        row += 1;
    }
    out
}

fn text_width(font: Font, text: &str) -> u16 {
    text.chars().map(|c| glyphs::glyph(font, c as u16).width as u16).sum()
}

const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];

/// Chiffre dans un rectangle opaque : police de l'interface, agrandie de `scale`, centré.
#[inline(never)]
fn digit(width: u16, height: u16, n: u8, scale: u8, background: u16, color: u16) -> Drawing {
    let mut d = Drawing::new(width, height);
    d.fill(background);
    // Les chiffres de la police occupent les lignes 4 à 12 de ses 16.
    let top = (height as i16 - 9 * scale as i16) / 2 - 4 * scale as i16;
    d.text_centered(width as i16 / 2, top, Font::Ui, scale, DIGITS[n.min(9) as usize], color);
    d
}

fn english() -> bool {
    texts::last_language() == LANGUAGE_ENGLISH
}

// Icônes, 12 × 12 au plus.
const SPEAKER: &[u16] = &bits(["    #", "   ##  #", "##### # #", "##### # #", "##### # #", "##### # #", "   ##  #", "    #"]);
const NOTE: &[u16] = &bits([
    "    ########", "    ########", "    #      #", "    #      #", "    #      #", "    #      #", "    #      #", "  ###    ###", " ####   ####",
    " ####   ####", "  ##     ##",
]);
const FOLDER: &[u16] = &bits([
    "####", "#####", "############", "#          #", "#          #", "#          #", "#          #", "#          #", "#          #", "############",
]);
const PLAYLIST: &[u16] = &bits(["#######", "", "#######", "         ##", "#####    # #", "         #", "#####    #", "       ###", "       ###"]);
const GEAR: &[u16] = &bits([
    "    ####", " ## #### ##", " ##########", "  ###  ###", "####    ####", "####    ####", "  ###  ###", " ##########", " ## #### ##", "    ####",
]);
const SLIDERS: &[u16] = &bits([
    "   #     #", "   #     #", " #####   #", "   #     #", "   #   #####", "   #     #", "   #     #", "   #     #",
]);
const PERSON: &[u16] = &bits(["  ###", " #   #", " #   #", "  ###", "", " #####", "#     #", "#     #"]);
const DISC: &[u16] = &bits(["  ###", " #   #", "#  #  #", "# # # #", "#  #  #", " #   #", "  ###"]);
const BARS: &[u16] = &bits(["#", "#  #", "#  #  #", "#  #  #", "#  #  #", "#  #  #"]);
const PLAY: &[u16] = &bits(["##", "####", "######", "########", "##########", "########", "######", "####", "##"]);
const PAUSE: &[u16] = &bits(["###  ###"; 11]);
const HEADPHONE: &[u16] = &bits(["   #######", "  #       #", " #         #", " #         #", "###       ###", "###       ###", "###       ###", "###       ###"]);
const BLUETOOTH: &[u16] = &bits(["   #", "   ##", "#  # #", " ## #", "  ##", " ## #", "#  # #", "   ##", "   #"]);
const CARD: &[u16] = &bits(["   #####", "  #    #", " #     #", "#      #", "#      #", "#      #", "#      #", "########"]);
const REPEAT: &[u16] = &bits([
    "  ########", " #        #", "#        ###", "#         #", "", " #         #", "###        #", " #        #", "  ########",
]);
const REPEAT_ONE: &[u16] = &bits([
    "  ########", " #        #", "#    #   ###", "#   ##    #", "     #", " #   #     #", "###  #     #", " #        #", "  ########",
]);
const SEQUENTIAL: &[u16] = &bits(["", "        #", "        ##", "############", "        ##", "        #"]);
const SHUFFLE: &[u16] = &bits(["         #", "###    ####", "   #  #  #", "    ##", "    ##", "   #  #  #", "###    ####", "         #"]);
const PICTURE: &[u16] = &bits([
    "############", "#          #", "#   ##     #", "#   ##     #", "#          #", "#     #    #", "#    ###   #", "#  ####### #", "############",
]);
const WAVE: &[u16] = &bits(["", "  ##", " #  #", "#    #     #", "      #   #", "       ###"]);
const GAIN: &[u16] = &bits(["          ##", "       ## ##", "    ## ## ##", " ## ## ## ##"]);
const BUTTONS: &[u16] = &bits([" ##########", "#          #", "#  #       #", "# ###  ### #", "#  #       #", "#          #", " ##########"]);
const UP_DOWN: &[u16] = &bits(["   #", "  ###", " #####", "", " #####", "  ###", "   #"]);
const LINES: &[u16] = &bits(["##########", "", "#######", "", "#########", "", "#####"]);
const BALANCE: &[u16] = &bits(["#          #", "#    #     #", "############", "#    #     #", "#          #"]);
const SCREEN: &[u16] = &bits(["############", "#          #", "#          #", "#          #", "#          #", "############", "     ##", "   ######"]);
const POWER: &[u16] = &bits(["     ##", "  #  ##  #", " #   ##   #", "#    ##    #", "#          #", "#          #", " #        #", "  ########"]);
const CLOCK: &[u16] = &bits(["   ######", " ##      ##", "#    #     #", "#    #     #", "#    ####  #", "#          #", " ##      ##", "   ######"]);
const LETTERS: &[u16] = &bits(["   ##", "  #  #", " #    #", " ######  ##", " #    # # #", " #    #  ###"]);
const INFO: &[u16] = &bits(["    ##", "", "   ###", "    ##", "    ##", "    ##", "   ####"]);
const REFRESH: &[u16] = &bits([
    "    #####", "  ##     #", " #      ###", "#        #", "#", "#", "#        #", " #      #", "  ######",
]);
const DRIVE: &[u16] = &bits(["############", "#          #", "#          #", "############", "#        # #", "############"]);
const SLASH: &[u16] = &bits(["   #", "   #", "  #", "  #", "  #", " #", " #", "#", "#"]);
const COLON: &[u16] = &bits(["", "", "##", "##", "", "", "##", "##"]);

/// Icônes des menus de réglages, dans l'ordre de `Image::IconUnselected`.
const SETTING_ICONS: [Image; 18] = [
    Image::IconCover,
    Image::IconVolumeLimit,
    Image::IconRepeat,
    Image::IconEqualizer,
    Image::IconFilter,
    Image::IconGain,
    Image::IconKeys,
    Image::IconVolumeKeys,
    Image::IconLyrics,
    Image::IconBalance,
    Image::IconBluetooth,
    Image::IconScreen,
    Image::IconPower,
    Image::IconClock,
    Image::IconLanguage,
    Image::IconInfo,
    Image::IconFormats,
    Image::IconReset,
];

/// Place d'une icône de réglages dans `SETTING_ICONS`.
pub fn setting_icon_index(image: Image) -> u8 {
    SETTING_ICONS.iter().position(|icon| *icon == image).unwrap_or(0) as u8
}

fn setting_art(image: Image) -> &'static [u16] {
    match image {
        Image::IconCover => PICTURE,
        Image::IconVolumeLimit => SPEAKER,
        Image::IconRepeat => REPEAT,
        Image::IconEqualizer => SLIDERS,
        Image::IconFilter => WAVE,
        Image::IconGain => GAIN,
        Image::IconKeys => BUTTONS,
        Image::IconVolumeKeys => UP_DOWN,
        Image::IconLyrics => LINES,
        Image::IconBalance => BALANCE,
        Image::IconBluetooth => BLUETOOTH,
        Image::IconScreen => SCREEN,
        Image::IconPower => POWER,
        Image::IconClock => CLOCK,
        Image::IconLanguage => LETTERS,
        Image::IconInfo => INFO,
        Image::IconFormats => NOTE,
        _ => REFRESH,
    }
}

/// Icône transparente de `width` × `height`.
#[inline(never)]
fn icon(width: u16, height: u16, art: &'static [u16], color: u16) -> Drawing {
    let mut d = Drawing::new(width, height);
    d.art_centered(art, 1, color);
    d
}

/// Icône opaque sur le fond de la barre du haut.
#[inline(never)]
fn bar_icon(width: u16, height: u16, art: &'static [u16], color: u16) -> Drawing {
    let mut d = Drawing::new(width, height);
    d.fill(BG).art_centered(art, 1, color);
    d
}

/// Écran d'accueil : la grande icône de l'onglet, puis les cinq onglets en bas.
#[inline(never)]
fn home(selected: usize) -> Drawing {
    const TABS: [&[u16]; 5] = [FOLDER, PLAYLIST, NOTE, SLIDERS, GEAR];
    const SLOT_Y: i16 = 126;
    const SLOT_W: u16 = 40;
    const SLOT_H: u16 = 32;
    const SLOT_STEP: i16 = 48;
    let mut d = Drawing::new(320, 170);
    d.fill(BG).status_bar();
    let (w, h) = art_size(TABS[selected], 5);
    d.art(160 - w as i16 / 2, 70 - h as i16 / 2, TABS[selected], 5, ACCENT);
    for (i, art) in TABS.iter().enumerate() {
        let x = 160 - SLOT_W as i16 / 2 + (i as i16 - 2) * SLOT_STEP;
        let chosen = i == selected;
        if chosen {
            d.round(x, SLOT_Y, SLOT_W, SLOT_H, 6, SELECTION);
        }
        let (w, h) = art_size(art, 1);
        d.art(x + (SLOT_W as i16 - w as i16) / 2, SLOT_Y + (SLOT_H as i16 - h as i16) / 2, art, 1, if chosen { ACCENT } else { MUTED });
    }
    d
}

/// Bobines fixes, transparentes entre elles : rien d'autre ne se pose dans leur bande.
#[inline(never)]
fn reels(width: u16, height: u16) -> Drawing {
    let mut d = Drawing::new(width, height);
    let size = 44;
    let top = (height as i16 - size as i16) / 2;
    for center in [60, 260] {
        let x = center - size as i16 / 2;
        d.shape(x, top, size, size, LINE, Shape::Ring(4));
        d.shape(x + 16, top + 16, 12, 12, MUTED, Shape::Disc);
    }
    d
}

/// La drawing d'une image.
pub fn drawing(image: Image) -> Drawing {
    match image {
        Image::HomeFiles => home(0),
        Image::HomeLibrary => home(1),
        Image::HomeMusic => home(2),
        Image::HomeMusicSettings => home(3),
        Image::HomeSystem => home(4),
        Image::ListBackground => {
            let mut d = Drawing::new(320, 170);
            d.fill(BG).status_bar();
            d.round(4, 23, 129, 144, 4, PANEL);
            d.round(137, 23, 180, 144, 4, PANEL);
            d
        }
        Image::PlayerBackground => {
            let mut d = Drawing::new(320, 170);
            d.fill(BG).status_bar();
            d.art(36, 134, PERSON, 1, MUTED).art(120, 134, DISC, 1, MUTED).art(205, 134, BARS, 1, MUTED);
            d
        }
        Image::CoverBackground => {
            let mut d = Drawing::new(320, 170);
            d.fill(BG).status_bar();
            d.art(183, 62, PERSON, 1, MUTED).art(183, 84, DISC, 1, MUTED).art(183, 107, BARS, 1, MUTED);
            d
        }
        Image::CoverBlank => {
            let mut d = Drawing::new(136, 127);
            d.fill(BG).round(4, 0, 128, 127, 6, PANEL).art_centered(NOTE, 3, LINE);
            d
        }
        Image::CoverPanelBlank => fill(159, 100, BG),
        Image::CoverBadgeBlank => fill(21, 13, BG),
        Image::VolumeBackground => {
            let mut d = Drawing::new(320, 170);
            d.fill(BG).status_bar();
            d.shape(41, 42, (TICK_COUNT * TICK_STEP) as u16, TALL_TICK as u16, LINE, Shape::Ticks);
            d.round(118, 68, 84, 36, 6, PANEL);
            d
        }
        Image::Goodbye => {
            let mut d = Drawing::new(320, 170);
            d.fill(BG).text_centered(160, 70, Font::Ui, 2, if english() { "See you" } else { "À bientôt" }, ACCENT);
            d
        }
        Image::Battery(level) => battery(level, false),
        Image::BatteryCharging(level) => battery(level, true),
        Image::Radio { checked, focused } => {
            let color = if focused { ACCENT } else { MUTED };
            let mut d = Drawing::new(15, if checked { 16 } else { 15 });
            d.shape(1, 1, 13, 13, color, Shape::Ring(2));
            if checked {
                d.shape(4, 4, 7, 7, color, Shape::Disc);
            }
            d
        }
        Image::SubmenuIcon => icon(16, 15, GEAR, MUTED),
        Image::IconUnselected(index) => icon(20, 20, setting_art(SETTING_ICONS[(index as usize).min(SETTING_ICONS.len() - 1)]), MUTED),
        Image::IconCover
        | Image::IconVolumeLimit
        | Image::IconRepeat
        | Image::IconEqualizer
        | Image::IconFilter
        | Image::IconGain
        | Image::IconKeys
        | Image::IconVolumeKeys
        | Image::IconLyrics
        | Image::IconBalance
        | Image::IconBluetooth
        | Image::IconScreen
        | Image::IconPower
        | Image::IconClock
        | Image::IconLanguage
        | Image::IconInfo
        | Image::IconFormats
        | Image::IconReset => icon(20, 20, setting_art(image), ACCENT),
        Image::Digit(n) => digit(9, 12, n, 1, BG, ACCENT),
        Image::SmallDigit(n) => digit(7, 10, n, 1, BG, ACCENT),
        Image::SmallSlash => bar_icon(4, 9, SLASH, ACCENT),
        Image::SmallColon => bar_icon(2, 9, COLON, ACCENT),
        Image::Reel(_) => reels(320, 60),
        Image::Headphone => bar_icon(15, 14, HEADPHONE, ACCENT),
        Image::PlayIcon => bar_icon(12, 13, PLAY, ACCENT),
        Image::PauseIcon => bar_icon(10, 13, PAUSE, ACCENT),
        Image::ProgressKnob => fill(3, 4, ACCENT),
        Image::FilterName(n) => {
            const NAMES: [&str; 5] = ["FAST-LL", "FAST-PC", "SLOW-LL", "SLOW-PC", "NON-OS"];
            let mut d = Drawing::new(53, 12);
            d.fill(BG).text(0, 0, Font::Small, 1, NAMES[(n as usize).min(NAMES.len() - 1)], MUTED);
            d
        }
        Image::EqBadge(n) => {
            const NAMES: [&str; 8] = ["NOR", "RET", "BAS", "MET", "POP", "JAZ", "ORI", "PER"];
            let mut d = Drawing::new(21, 14);
            d.fill(BG).shape(0, 0, 21, 14, MUTED, Shape::Outline(2, 1));
            d.text_centered(11, 1, Font::Small, 1, NAMES[(n as usize).min(NAMES.len() - 1)], MUTED);
            d
        }
        Image::RepeatAllIcon => bar_icon(16, 16, REPEAT, ACCENT),
        Image::RepeatOneIcon => bar_icon(16, 16, REPEAT_ONE, ACCENT),
        Image::SequentialIcon => bar_icon(16, 16, SEQUENTIAL, ACCENT),
        Image::ShuffleIcon => bar_icon(16, 14, SHUFFLE, ACCENT),
        // Légendes des modes de touches : laissées vides pour l'instant.
        Image::KeyModeLegend => fill(176, 66, PANEL),
        Image::VolumeKeysLegend => fill(155, 91, PANEL),
        Image::BadgeSq => badge("SQ", BADGE_SQ),
        Image::BadgeHr => badge("HR", BADGE_HR),
        Image::VolumeReel(_) => reels(320, 59),
        Image::VolumeDigit(n) => digit(12, 19, n, 2, PANEL, ACCENT),
        Image::VolumeLabel => {
            let mut d = Drawing::new(99, 16);
            d.fill(BG).text_centered(50, 0, Font::Ui, 1, "-   VOL   +", ACCENT);
            d
        }
        Image::UpdateBar(n) => {
            let mut d = Drawing::new(90, 16);
            d.round(0, 4, 90, 8, 4, LINE).round(4 + n as i16 * 18, 4, 28, 8, 4, ACCENT);
            d
        }
        Image::ClockBackground => {
            let mut d = Drawing::new(320, 170);
            d.fill(BG).round(54, 66, 96, 68, 8, PANEL).round(176, 66, 96, 68, 8, PANEL);
            d
        }
        Image::ClockDigit(n) => digit(42, 56, n, 6, PANEL, ACCENT),
        Image::TimeBackground => {
            const BOX_X: [i16; 3] = [83, 141, 199];
            let labels: [&str; 6] =
                if english() { ["year", "month", "day", "hour", "min", "sec"] } else { ["année", "mois", "jour", "heure", "min", "sec"] };
            let mut d = Drawing::new(320, 170);
            d.fill(BG);
            for (i, label) in labels.iter().enumerate() {
                let (x, y) = (BOX_X[i % 3], if i < 3 { 19 } else { 92 });
                d.round(x, y, 40, 40, 4, PANEL);
                d.text_centered(x + 20, y + 42, Font::Small, 1, label, MUTED);
            }
            d
        }
        Image::TimeArrow => {
            let mut d = Drawing::new(18, 9);
            d.shape(0, 0, 18, 9, HOT, Shape::TriangleDown);
            d
        }
        Image::Dialog => {
            let mut d = Drawing::new(240, 100);
            d.round(0, 0, 240, 100, 8, DIALOG);
            d
        }
        Image::DialogButtons(confirm) => {
            let mut d = Drawing::new(188, 28);
            d.fill(DIALOG);
            d.round(14, 2, 70, 24, 4, if confirm { HOT } else { BUTTON });
            d.round(89, 2, 70, 24, 4, if confirm { BUTTON } else { HOT });
            d
        }
        Image::BluetoothIcon => bar_icon(11, 12, BLUETOOTH, ACCENT),
        Image::CardIcon => bar_icon(9, 11, CARD, ACCENT),
        Image::BalancePanel => {
            let mut d = Drawing::new(179, 142);
            d.fill(PANEL);
            d.text(10, 58, Font::Ui, 1, "L", MUTED).text(160, 58, Font::Ui, 1, "R", MUTED);
            d.round(26, 67, 128, 8, 4, LINE);
            d
        }
        Image::BalanceDigit(n) => digit(7, 13, n, 1, PANEL, ACCENT),
        Image::BalanceLeft => letter(7, "L"),
        Image::BalanceRight => letter(8, "R"),
        Image::BalanceKnob(editing) => {
            let mut d = Drawing::new(7, 15);
            d.round(0, 0, 7, 15, 3, if editing { HOT } else { ACCENT });
            d
        }
        Image::BalanceFill => fill(1, 8, HOT),
        Image::EqBackground => {
            const BANDS: [&str; 5] = ["100", "300", "1K", "3K", "10K"];
            let mut d = Drawing::new(320, 170);
            d.fill(BG).status_bar();
            d.text(4, 41, Font::Small, 1, "+10", MUTED).text(10, 91, Font::Small, 1, "0", MUTED).text(4, 141, Font::Small, 1, "-10", MUTED);
            d.text(296, 141, Font::Small, 1, "dB", MUTED);
            for (i, band) in BANDS.iter().enumerate() {
                d.text_centered(50 + 55 * i as i16, 156, Font::Small, 1, band, MUTED);
            }
            d
        }
        Image::EqColumn(arrow) => {
            let mut d = Drawing::new(24, 127);
            d.fill(BG).round(10, 16, 4, 106, 2, LINE);
            if arrow {
                d.shape(6, 2, 12, 7, HOT, Shape::TriangleDown);
            }
            d
        }
        Image::EqKnob(selected) => {
            let mut d = Drawing::new(24, 11);
            d.round(0, 0, 24, 11, 3, if selected { HOT } else { MUTED });
            d
        }
        Image::VolumeTickTall => fill(2, 9, ACCENT),
        Image::VolumeTickShort => fill(2, 6, ACCENT),
        Image::LibraryNowPlaying => icon(21, 21, PLAY, ACCENT),
        Image::LibraryAll => icon(21, 20, LINES, ACCENT),
        Image::LibraryArtists => icon(20, 20, PERSON, ACCENT),
        Image::LibraryAlbums => icon(20, 20, DISC, ACCENT),
        Image::LibraryGenres => icon(21, 20, BARS, ACCENT),
        Image::LibraryFolders => icon(20, 21, FOLDER, ACCENT),
        Image::LibraryPlaylists => icon(20, 20, PLAYLIST, ACCENT),
        Image::LibraryUpdate => icon(20, 20, REFRESH, ACCENT),
        Image::SelectionLeft => selection(129),
        Image::SelectionRight => selection(180),
        Image::DriveIcon => icon(21, 20, DRIVE, ACCENT),
        Image::ListFolder(selected) => icon(if selected { 14 } else { 13 }, 13, FOLDER, if selected { ACCENT } else { MUTED }),
        Image::ListAudio(selected) => icon(14, 16, NOTE, if selected { ACCENT } else { MUTED }),
        Image::ListPlaylist(selected) => icon(12, 14, PLAYLIST, if selected { ACCENT } else { MUTED }),
    }
}

#[inline(never)]
fn fill(width: u16, height: u16, color: u16) -> Drawing {
    let mut d = Drawing::new(width, height);
    d.fill(color);
    d
}

#[inline(never)]
fn selection(width: u16) -> Drawing {
    let mut d = Drawing::new(width, 24);
    d.fill(PANEL).round(0, 0, width, 24, 4, SELECTION);
    d
}

#[inline(never)]
fn letter(width: u16, text: &'static str) -> Drawing {
    let mut d = Drawing::new(width, 13);
    d.fill(PANEL).text(0, -2, Font::Ui, 1, text, ACCENT);
    d
}

#[inline(never)]
fn badge(text: &'static str, color: u16) -> Drawing {
    let mut d = Drawing::new(19, 11);
    d.round(0, 0, 19, 11, 2, color).text_centered(10, 0, Font::Small, 1, text, BG);
    d
}

/// Batterie : contour, téton, et `level` barres de 0 à 4.
#[inline(never)]
fn battery(level: u8, charging: bool) -> Drawing {
    let color = if charging {
        CHARGING
    } else if level == 0 {
        LOW
    } else {
        ACCENT
    };
    let mut d = Drawing::new(20, 12);
    d.fill(BG).shape(0, 0, 18, 12, color, Shape::Outline(2, 1)).shape(18, 4, 2, 4, color, Shape::Fill);
    for bar in 0..level.min(4) as i16 {
        d.shape(3 + bar * 4, 3, 3, 6, color, Shape::Fill);
    }
    d
}
