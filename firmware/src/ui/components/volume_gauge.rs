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

pub fn draw_ticks(pack: &mut Pack, volume: u8, swapped: bool) {
    pack.draw_part(Image::VolumeBackground, TICKS_X, TICKS_Y, TICKS_WIDTH, TICKS_HEIGHT);
    for tick in 0..(volume / LEVELS_PER_TICK) as u16 {
        let x = if swapped { FIRST_TICK_X + tick * TICK_STEP } else { LAST_TICK_X - tick * TICK_STEP };
        if (tick % 2 == 1) != swapped {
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
