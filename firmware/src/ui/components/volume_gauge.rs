//! Écran de volume : la graduation et la valeur en grands chiffres.
//!
//! Le fond contient déjà les graduations éteintes : on allume celles qu'il faut. Il y en a
//! 60, soit une pour deux niveaux. Elles partent de la droite, ou de la gauche si les
//! touches de volume sont inversées.
use crate::resources::{Image, Pack};

const LAST_TICK_X: u16 = 277;
const FIRST_TICK_X: u16 = 41;
const TICK_STEP: u16 = 4;
const TICKS_X: u16 = 41;
const TICKS_Y: u16 = 42;
const TICKS_WIDTH: u16 = 238;
const TICKS_HEIGHT: u16 = 9;
const SHORT_TICK_Y: u16 = 45;
const LEVELS_PER_TICK: u8 = 2;
const DIGITS_X: u16 = 140;
const DIGITS_Y: u16 = 76;
const DIGIT_STEP: u16 = 14;

/// Graduations pour `volume`. `before` : le niveau affiché jusque-là, et seules les
/// graduations qui changent sont dessinées ou effacées. Tout effacer puis rallumer jusqu'à
/// 60 graduations à chaque pas faisait clignoter l'écran sur le vrai lecteur.
pub fn draw_ticks(pack: &mut Pack, before: Option<u8>, volume: u8, swapped: bool) {
    let to = (volume / LEVELS_PER_TICK) as u16;
    let from = match before {
        Some(level) => (level / LEVELS_PER_TICK) as u16,
        None => {
            pack.draw_part(Image::VolumeBackground, TICKS_X, TICKS_Y, TICKS_WIDTH, TICKS_HEIGHT);
            0
        }
    };
    for tick in from.min(to)..from.max(to) {
        let x = if swapped { FIRST_TICK_X + tick * TICK_STEP } else { LAST_TICK_X - tick * TICK_STEP };
        if tick >= to {
            pack.draw_part(Image::VolumeBackground, x, TICKS_Y, TICK_STEP, TICKS_HEIGHT);
        } else if (tick % 2 == 1) != swapped {
            pack.draw(Image::VolumeTickTall, x, TICKS_Y);
        } else {
            pack.draw(Image::VolumeTickShort, x, SHORT_TICK_Y);
        }
    }
}

pub fn draw_value(pack: &mut Pack, volume: u8) {
    let v = volume as u32;
    for (i, digit) in [v / 100, v / 10 % 10, v % 10].into_iter().enumerate() {
        pack.draw(Image::VolumeDigit(digit as u8), DIGITS_X + i as u16 * DIGIT_STEP, DIGITS_Y);
    }
}
