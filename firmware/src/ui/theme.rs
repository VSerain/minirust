//! Couleurs et dimensions de l'interface. Pour changer l'apparence, c'est ici.
use crate::resources::drawings::{ACCENT, BG, HOT, PANEL, SELECTION};
use minirust_sdk::display::rgb;

/// Couleurs de l'interface, pour ce que le code dessine lui-même.
pub struct Palette {
    /// Titre de la barre du haut et texte de la ligne sélectionnée.
    pub accent: u16,
    /// Texte des listes.
    pub text: u16,
    /// Texte de l'écran de lecture.
    pub player_text: u16,
    /// Fond des panneaux, et intérieur de la barre de sélection.
    pub panel: u16,
    pub selection: u16,
    /// Ligne de format de l'écran de lecture.
    pub format_line: u16,
    /// Barre d'avancement, ses deux lignes : partie jouée et reste. Puis le fond autour.
    pub progress_done: [u16; 2],
    pub progress_left: [u16; 2],
    pub progress_zone: u16,
}

const BLUE: u16 = rgb(66, 154, 247);

/// Un seul thème, sombre : ses couleurs vont avec les dessins de `resources::drawings`.
const PALETTE: Palette = Palette {
    accent: ACCENT,
    text: rgb(214, 218, 224),
    player_text: ACCENT,
    panel: PANEL,
    selection: SELECTION,
    format_line: BLUE,
    progress_done: [HOT, HOT],
    progress_left: [rgb(62, 67, 74), rgb(62, 67, 74)],
    progress_zone: BG,
};

/// Un seul thème : le choix du menu, gardé dans les réglages, est sans effet.
pub fn set(_index: usize) {}

pub fn palette() -> &'static Palette {
    &PALETTE
}

/// Couleur du texte d'une ligne de liste.
pub fn row_text(selected: bool) -> u16 {
    if selected {
        palette().accent
    } else {
        palette().text
    }
}

pub const MUTED: u16 = rgb(150, 156, 166);

/// Pas d'une ligne de liste et position de la première.
pub const ROW_STEP: u16 = 24;
pub const FIRST_ROW: u16 = 25;
pub const VISIBLE_ROWS: usize = 6;
/// Décalage du texte dans une ligne.
pub const ROW_PADDING_X: u16 = 8;
pub const ROW_PADDING_Y: u16 = 3;
