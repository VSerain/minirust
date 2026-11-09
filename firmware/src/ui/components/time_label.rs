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
