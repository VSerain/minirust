//! Panneau de la balance : titre, valeur et curseur L/R, sur le fond d'origine.
use super::text;
use crate::resources::{Image, Pack};
use crate::ui::theme;

const PANEL_X: u16 = 137;
const PANEL_Y: u16 = 23;
const PANEL_WIDTH: u16 = 179;
const TITLE_Y: u16 = 41;
const DIGITS_X: u16 = 222;
const ZERO_X: u16 = 220;
const DIGITS_Y: u16 = 69;
const DIGIT_STEP: u16 = 7;
/// Largeur du L ou du R, placé devant les chiffres.
const SIDE_WIDTH: u16 = 7;
const KNOB_CENTER_X: i16 = 223;
const KNOB_Y: u16 = 86;
const KNOB_STEP: i16 = 5;
const FILL_CENTER_X: i16 = 226;
const FILL_Y: u16 = 90;

/// Dessine le panneau. `editing` : le curseur devient rouge pendant le réglage.
pub fn draw(pack: &mut Pack, title: &[u16], value: i8, editing: bool) {
    pack.draw(Image::BalancePanel, PANEL_X, PANEL_Y);
    text::draw_centered(PANEL_X, PANEL_WIDTH, TITLE_Y, title, theme::palette().text);
    let amount = value.unsigned_abs();
    if value != 0 {
        let side = if value < 0 { Image::BalanceLeft } else { Image::BalanceRight };
        pack.draw(side, DIGITS_X - SIDE_WIDTH, DIGITS_Y);
    }
    // Sans lettre devant, le zéro est centré.
    let digits_x = if value == 0 { ZERO_X } else { DIGITS_X };
    pack.draw(Image::BalanceDigit(amount / 10), digits_x, DIGITS_Y);
    pack.draw(Image::BalanceDigit(amount % 10), digits_x + DIGIT_STEP, DIGITS_Y);
    let knob = KNOB_CENTER_X + value as i16 * KNOB_STEP;
    let reach = FILL_CENTER_X + value as i16 * KNOB_STEP;
    for x in FILL_CENTER_X.min(reach)..FILL_CENTER_X.max(reach) {
        pack.draw(Image::BalanceFill, x as u16, FILL_Y);
    }
    pack.draw(Image::BalanceKnob(editing), knob as u16, KNOB_Y);
}
