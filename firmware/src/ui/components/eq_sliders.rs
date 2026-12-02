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

/// Une bande : sa colonne et son curseur, pour le moteur de rendu.
pub struct Band {
    pub index: usize,
    pub db: i8,
    pub chosen: bool,
    /// Tailles de la colonne et du curseur.
    pub column: (u16, u16),
    pub knob: (u16, u16),
}

impl Band {
    fn knob_y(db: i8) -> u16 {
        (KNOB_ZERO_Y - db as i16 * PIXELS_PER_DB) as u16
    }
}

impl crate::ui::render::Component for Band {
    /// La colonne, et toute la course du curseur.
    fn area(&self) -> minirust_sdk::display::Rect {
        let x = FIRST_X + self.index as u16 * STEP_X;
        let top = COLUMN_Y.min(Self::knob_y(crate::engine::effects::custom_eq_tables::MAX_DB));
        let bottom = (COLUMN_Y + self.column.1).max(Self::knob_y(-crate::engine::effects::custom_eq_tables::MAX_DB) + self.knob.1);
        minirust_sdk::display::Rect::new(x, top, self.column.0.max(self.knob.0), bottom - top)
    }

    fn draw(&self, pack: &mut Pack) {
        let x = FIRST_X + self.index as u16 * STEP_X;
        pack.draw(Image::EqColumn(self.chosen), x, COLUMN_Y);
        pack.draw(Image::EqKnob(self.chosen), x, Self::knob_y(self.db));
    }
}
