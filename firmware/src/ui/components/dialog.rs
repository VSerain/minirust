//! Petite fenêtre de message, au milieu de l'écran.
use super::text;
use crate::resources::{Image, Pack};
use crate::ui::theme;

const X: u16 = 40;
const Y: u16 = 40;
const WIDTH: u16 = 240;
const TEXT_Y: u16 = 80;
const QUESTION_Y: u16 = 70;
const BUTTONS_X: u16 = 66;
const BUTTONS_Y: u16 = 106;
const YES_X: u16 = 80;
const NO_X: u16 = 155;
const BUTTON_WIDTH: u16 = 70;
const BUTTON_TEXT_Y: u16 = 111;

/// Fenêtre de confirmation. `confirm` : le bouton Confirmer est sélectionné, sinon Annuler.
pub fn draw_question(pack: &mut Pack, question: &[u16], yes: &[u16], no: &[u16], confirm: bool) {
    pack.draw_keyed(Image::Dialog, X, Y);
    text::draw_centered(X, WIDTH, QUESTION_Y, question, theme::palette().accent);
    pack.draw(Image::DialogButtons(confirm), BUTTONS_X, BUTTONS_Y);
    text::draw_centered(YES_X, BUTTON_WIDTH, BUTTON_TEXT_Y, yes, theme::palette().accent);
    text::draw_centered(NO_X, BUTTON_WIDTH, BUTTON_TEXT_Y, no, theme::palette().accent);
}

pub fn draw(pack: &mut Pack, message: &[u16]) {
    pack.draw_keyed(Image::Dialog, X, Y);
    text::draw_centered(X, WIDTH, TEXT_Y, message, theme::palette().accent);
}
