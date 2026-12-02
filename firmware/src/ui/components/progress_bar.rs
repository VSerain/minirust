//! Barre d'avancement de la lecture : partie jouée, curseur, reste.
use crate::resources::{Image, Pack};
use crate::ui::theme;
use minirust_sdk::display;

pub const WIDTH: u16 = 290;
const X: u16 = 20;
const Y: u16 = 153;
const HEIGHT: u16 = 2;
const ZONE_X: u16 = 19;
const ZONE_Y: u16 = 152;
const ZONE_WIDTH: u16 = 292;
const ZONE_HEIGHT: u16 = 5;
const KNOB_Y: u16 = 152;

/// `done` va de 0 à `WIDTH`.
pub fn draw(pack: &mut Pack, done: u16) {
    let done = done.min(WIDTH);
    let palette = theme::palette();
    display::fill(ZONE_X, ZONE_Y, ZONE_WIDTH, ZONE_HEIGHT, palette.progress_zone);
    for line in 0..HEIGHT {
        display::fill(X, Y + line, done, 1, palette.progress_done[line as usize]);
        display::fill(X + done, Y + line, WIDTH - done, 1, palette.progress_left[line as usize]);
    }
    pack.draw(Image::ProgressKnob, X + done, KNOB_Y);
}

/// La barre de progression, pour le moteur de rendu. `done` va de 0 à `WIDTH`.
pub struct ProgressBar {
    pub done: u16,
    /// Taille du bouton.
    pub knob: (u16, u16),
}

impl crate::ui::render::Component for ProgressBar {
    fn area(&self) -> display::Rect {
        let right = (ZONE_X + ZONE_WIDTH).max(X + WIDTH + self.knob.0);
        let bottom = (ZONE_Y + ZONE_HEIGHT).max(KNOB_Y + self.knob.1);
        display::Rect::new(ZONE_X, ZONE_Y, right - ZONE_X, bottom - ZONE_Y)
    }

    fn draw(&self, pack: &mut Pack) {
        draw(pack, self.done);
    }
}
