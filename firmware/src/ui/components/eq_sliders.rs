//! Glissières de l'égaliseur personnalisé, une par bande, sur le fond d'origine.
//!
//! Le fond porte déjà les graduations et les fréquences. On y pose, pour chaque bande, sa
//! colonne (avec la flèche rouge au-dessus pour la bande choisie) puis son curseur, rouge
//! sur la bande choisie et gris ailleurs. Positions relevées sur le firmware d'origine.
use crate::resources::{Image, Pack};

const FIRST_X: u16 = 38;
const STEP_X: u16 = 55;
const COLUMN_Y: u16 = 26;
/// Hauteur du curseur à 0 dB ; chaque dB le déplace de `PIXELS_PER_DB`.
const KNOB_ZERO_Y: i16 = 92;
const PIXELS_PER_DB: i16 = 5;

/// Dessine tout l'écran sauf la barre du haut. `selected` : bande en cours de réglage.
pub fn draw(pack: &mut Pack, bands: &[i8], selected: usize) {
    pack.draw(Image::EqBackground, 0, 0);
    for (band, &db) in bands.iter().enumerate() {
        let x = FIRST_X + band as u16 * STEP_X;
        let chosen = band == selected;
        pack.draw(Image::EqColumn(chosen), x, COLUMN_Y);
        let y = KNOB_ZERO_Y - db as i16 * PIXELS_PER_DB;
        pack.draw(Image::EqKnob(chosen), x, y as u16);
    }
}
