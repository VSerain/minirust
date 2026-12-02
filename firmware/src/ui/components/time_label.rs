//! Durée au format hh:mm:ss, avec les chiffres d'origine.
use crate::resources::{Image, Pack};

const DIGIT_WIDTH: u16 = 7;
const COLON_WIDTH: u16 = 3;

fn draw_pair(pack: &mut Pack, x: u16, y: u16, value: u32) {
    pack.draw(Image::SmallDigit((value / 10 % 10) as u8), x, y);
    pack.draw(Image::SmallDigit((value % 10) as u8), x + DIGIT_WIDTH, y);
}

pub fn draw(pack: &mut Pack, x: u16, y: u16, seconds: u32) {
    let pair = 2 * DIGIT_WIDTH + COLON_WIDTH;
    draw_pair(pack, x, y, seconds / 3600);
    pack.draw(Image::SmallColon, x + 2 * DIGIT_WIDTH, y);
    draw_pair(pack, x + pair, y, seconds / 60 % 60);
    pack.draw(Image::SmallColon, x + pair + 2 * DIGIT_WIDTH, y);
    draw_pair(pack, x + 2 * pair, y, seconds % 60);
}

/// Un temps « 00:01:23 », pour le moteur de rendu.
pub struct TimeLabel {
    pub x: u16,
    pub y: u16,
    pub seconds: u32,
    /// Hauteur des chiffres.
    pub height: u16,
}

impl crate::ui::render::Component for TimeLabel {
    fn area(&self) -> minirust_sdk::display::Rect {
        minirust_sdk::display::Rect::new(self.x, self.y, 3 * (2 * DIGIT_WIDTH + COLON_WIDTH), self.height)
    }

    fn draw(&self, pack: &mut Pack) {
        draw(pack, self.x, self.y, self.seconds);
    }
}
