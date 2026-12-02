//! Panneau de paroles de l'écran avec pochette : la ligne d'avant, la ligne en cours mise en
//! avant, puis la suivante. Une ligne trop longue passe à la ligne, au milieu d'un mot s'il
//! le faut, comme sur le firmware d'origine.
use super::text;
use crate::resources::glyphs::Font;
use crate::resources::texts::Label;
use crate::resources::{Image, Pack};
use crate::ui::theme;
use minirust_sdk::display::rgb;

const PANEL_X: u16 = 161;
const PANEL_Y: u16 = 50;
const CENTER_X: u16 = 242;
const MAX_WIDTH: u16 = 156;
const PREVIOUS_Y: u16 = 64;
const CURRENT_Y: u16 = 80;
const LINE_STEP: u16 = 12;
/// Entre la dernière ligne en cours et la suivante.
const NEXT_STEP: u16 = 14;
const LAST_Y: u16 = 140;
const LIMIT_X: u16 = 320;
const DIMMED: u16 = rgb(148, 150, 148);

/// Écrit un texte centré sur plusieurs lignes. Renvoie la hauteur de la dernière.
fn draw_wrapped(label: &Label, mut y: u16, color: u16, max_lines: usize) -> u16 {
    let mut rest = label.as_slice();
    let mut last = y;
    for _ in 0..max_lines {
        if rest.is_empty() || y > LAST_Y {
            break;
        }
        let (mut count, mut used) = (0, 0);
        for c in rest {
            let width = text::width_in(Font::Small, &[*c]);
            if used + width > MAX_WIDTH {
                break;
            }
            used += width;
            count += 1;
        }
        let x = CENTER_X - used / 2;
        text::draw_in(Font::Small, x, y, &rest[..count.max(1)], color, LIMIT_X);
        rest = &rest[count.max(1)..];
        last = y;
        y += LINE_STEP;
    }
    last
}

pub fn draw(pack: &mut Pack, previous: &Label, current: &Label, next: &Label) {
    pack.draw(Image::CoverPanelBlank, PANEL_X, PANEL_Y);
    draw_wrapped(previous, PREVIOUS_Y, DIMMED, 1);
    let last = draw_wrapped(current, CURRENT_Y, theme::palette().player_text, 4);
    draw_wrapped(next, last + NEXT_STEP, DIMMED, 2);
}

/// Le panneau de paroles, à droite de la pochette : la ligne d'avant, celle du moment, la
/// suivante.
pub struct LyricsPanel {
    pub lines: [Label; 3],
    pub size: (u16, u16),
}

impl crate::ui::render::Component for LyricsPanel {
    fn area(&self) -> minirust_sdk::display::Rect {
        minirust_sdk::display::Rect::new(PANEL_X, PANEL_Y, self.size.0, self.size.1)
    }

    fn draw(&self, pack: &mut Pack) {
        draw(pack, &self.lines[0], &self.lines[1], &self.lines[2]);
    }
}
