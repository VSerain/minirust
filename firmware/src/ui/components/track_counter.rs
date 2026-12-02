//! Compteur de morceaux de la barre du haut : « 3/ 12 ».
use crate::resources::{Image, Pack};

const X: u16 = 67;
const Y: u16 = 6;
const DIGIT_WIDTH: u16 = 7;

/// Dessine un nombre à partir de `x`, et renvoie la position qui suit.
fn draw_number(pack: &mut Pack, mut x: u16, value: u32) -> u16 {
    let mut divider = 1;
    while value / divider >= 10 {
        divider *= 10;
    }
    while divider > 0 {
        pack.draw(Image::SmallDigit((value / divider % 10) as u8), x, Y);
        x += DIGIT_WIDTH;
        divider /= 10;
    }
    x
}

pub fn draw(pack: &mut Pack, current: u32, total: u32) {
    let x = draw_number(pack, X, current);
    pack.draw(Image::SmallSlash, x, Y);
    draw_number(pack, x + DIGIT_WIDTH, total);
}

/// « 12/345 » dans la barre d'état, pour le moteur de rendu.
pub struct TrackCounter {
    pub current: u32,
    pub total: u32,
    /// Hauteur des chiffres.
    pub height: u16,
}

impl crate::ui::render::Component for TrackCounter {
    fn area(&self) -> minirust_sdk::display::Rect {
        let digits = |mut value: u32| {
            let mut count = 1;
            while value >= 10 {
                value /= 10;
                count += 1;
            }
            count
        };
        let width = (digits(self.current) + 1 + digits(self.total) + 1) * DIGIT_WIDTH;
        minirust_sdk::display::Rect::new(X, Y, width, self.height)
    }

    fn draw(&self, pack: &mut Pack) {
        draw(pack, self.current, self.total);
    }
}
