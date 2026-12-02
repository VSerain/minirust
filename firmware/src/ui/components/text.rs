//! Texte. Tous les textes sont en UTF-16, comme les noms de fichiers et la police.
use crate::resources::glyphs::{self, Font};
use minirust_sdk::display;

/// Largeur d'un texte en pixels.
pub fn width(text: &[u16]) -> u16 {
    width_in(Font::Ui, text)
}

pub fn width_in(font: Font, text: &[u16]) -> u16 {
    text.iter().map(|c| glyphs::glyph(font, *c).width as u16).sum()
}

/// Écrit un texte sans effacer le fond, et s'arrête avant le pixel `limit`.
///
/// L'écran ne se relit pas : pour garder le fond, on ne dessine que les segments
/// allumés de chaque ligne du caractère.
pub fn draw(x: u16, y: u16, text: &[u16], color: u16, limit: u16) {
    draw_in(Font::Ui, x, y, text, color, limit);
}

pub fn draw_in(font: Font, x: u16, y: u16, text: &[u16], color: u16, limit: u16) {
    let mut left = x;
    for c in text {
        let glyph = glyphs::glyph(font, *c);
        let glyph_width = glyph.width as u16;
        if left + glyph_width > limit {
            break;
        }
        for (line, bits) in glyph.rows.iter().enumerate() {
            let lit = |column: u16| bits >> (15 - column) & 1 != 0;
            let mut column = 0;
            while column < glyph_width {
                if !lit(column) {
                    column += 1;
                    continue;
                }
                let start = column;
                while column < glyph_width && lit(column) {
                    column += 1;
                }
                display::fill(left + start, y + line as u16, column - start, 1, color);
            }
        }
        left += glyph_width;
    }
}

/// Écrit un texte centré dans une zone.
pub fn draw_centered(x: u16, zone: u16, y: u16, text: &[u16], color: u16) {
    let used = width(text).min(zone);
    draw(x + (zone - used) / 2, y, text, color, x + zone);
}

/// Écrit un nombre dans un tampon, et renvoie la partie utilisée.
pub fn number(value: u32, out: &mut [u16; 10]) -> &[u16] {
    let mut rest = value;
    let mut at = out.len();
    loop {
        at -= 1;
        out[at] = b'0' as u16 + (rest % 10) as u16;
        rest /= 10;
        if rest == 0 {
            return &out[at..];
        }
    }
}
