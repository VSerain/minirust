//! Écran de volume : la graduation et la valeur en grands chiffres.
//!
//! Le fond contient déjà les graduations éteintes : on allume celles qu'il faut. Il y en a
//! 60, soit une pour deux niveaux. Elles partent de la droite, ou de la gauche si les
//! touches de volume sont inversées.
use crate::resources::{Image, Pack};
use minirust_sdk::display::{self, Rect};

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

/// Où sont les graduations.
pub const TICKS: Rect = Rect::new(TICKS_X, TICKS_Y, TICKS_WIDTH, TICKS_HEIGHT);

/// Abscisse de la graduation `tick` (la première est à droite, ou à gauche si inversé).
fn tick_x(tick: u16, swapped: bool) -> u16 {
    if swapped { FIRST_TICK_X + tick * TICK_STEP } else { LAST_TICK_X - tick * TICK_STEP }
}

/// Graduations allumées pour `volume`, par-dessus le fond qui les porte éteintes. Sous
/// découpe, seules celles de la zone sont dessinées.
pub fn draw_ticks(pack: &mut Pack, volume: u8, swapped: bool) {
    let clip = display::clip().unwrap_or(Rect::SCREEN);
    for tick in 0..(volume / LEVELS_PER_TICK) as u16 {
        let x = tick_x(tick, swapped);
        if !Rect::new(x, TICKS_Y, TICK_STEP, TICKS_HEIGHT).touches(clip) {
            continue;
        }
        if (tick % 2 == 1) != swapped {
            pack.draw(Image::VolumeTickTall, x, TICKS_Y);
        } else {
            pack.draw(Image::VolumeTickShort, x, SHORT_TICK_Y);
        }
    }
}

/// Graduations qui changent entre deux niveaux : seule cette bande est à redessiner. Tout
/// effacer puis rallumer jusqu'à 60 graduations à chaque pas faisait clignoter l'écran sur le
/// vrai lecteur.
pub fn changed_ticks(before: u8, after: u8, swapped: bool) -> Rect {
    let (from, to) = ((before / LEVELS_PER_TICK) as u16, (after / LEVELS_PER_TICK) as u16);
    if from == to {
        return Rect::default();
    }
    let (low, high) = (from.min(to), from.max(to) - 1);
    let (a, b) = (tick_x(low, swapped), tick_x(high, swapped));
    Rect::new(a.min(b), TICKS_Y, a.max(b) - a.min(b) + TICK_STEP, TICKS_HEIGHT)
}

/// Où s'écrit la valeur, pour des chiffres de `size`.
pub fn value_area(size: (u16, u16)) -> Rect {
    Rect::new(DIGITS_X, DIGITS_Y, 2 * DIGIT_STEP + size.0, size.1)
}

pub fn draw_value(pack: &mut Pack, volume: u8) {
    let v = volume as u32;
    for (i, digit) in [v / 100, v / 10 % 10, v % 10].into_iter().enumerate() {
        pack.draw(Image::VolumeDigit(digit as u8), DIGITS_X + i as u16 * DIGIT_STEP, DIGITS_Y);
    }
}
