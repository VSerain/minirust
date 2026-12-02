//! Couleurs et dimensions de l'interface. Pour changer l'apparence, c'est ici.
use core::sync::atomic::{AtomicUsize, Ordering};
use minirust_sdk::display::rgb;

/// Couleurs d'un thème, relevées sur le firmware d'origine. Le reste vient de ses images.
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
const WHITE: u16 = rgb(255, 255, 255);
const BLACK: u16 = rgb(0, 0, 0);
const CYAN: u16 = rgb(115, 251, 247);

/// Dans l'ordre du menu : blanc, noir, rose, bleu, or.
const PALETTES: [Palette; 5] = [
    Palette {
        accent: CYAN,
        text: BLACK,
        player_text: BLACK,
        panel: WHITE,
        selection: rgb(189, 190, 189),
        format_line: BLUE,
        progress_done: [rgb(247, 101, 74), rgb(214, 101, 82)],
        progress_left: [rgb(74, 77, 74), rgb(74, 77, 74)],
        progress_zone: rgb(99, 101, 99),
    },
    Palette {
        accent: WHITE,
        text: WHITE,
        player_text: WHITE,
        panel: 0x10C3,
        selection: rgb(57, 56, 57),
        format_line: BLUE,
        progress_done: [rgb(231, 101, 74), rgb(231, 101, 74)],
        progress_left: [BLACK, BLACK],
        progress_zone: rgb(16, 20, 16),
    },
    Palette {
        accent: CYAN,
        text: rgb(41, 40, 41),
        player_text: rgb(41, 40, 41),
        panel: rgb(255, 227, 231),
        selection: rgb(255, 170, 173),
        format_line: BLUE,
        progress_done: [rgb(255, 69, 82), rgb(255, 69, 82)],
        progress_left: [rgb(156, 117, 123), rgb(156, 117, 123)],
        progress_zone: rgb(255, 170, 173),
    },
    Palette {
        accent: WHITE,
        text: BLACK,
        player_text: BLACK,
        panel: rgb(198, 219, 222),
        selection: rgb(41, 109, 123),
        format_line: BLUE,
        progress_done: [rgb(255, 101, 0), rgb(255, 101, 0)],
        progress_left: [rgb(33, 89, 99), rgb(16, 52, 57)],
        progress_zone: rgb(41, 109, 123),
    },
    Palette {
        accent: WHITE,
        text: BLACK,
        player_text: BLACK,
        panel: rgb(206, 134, 74),
        selection: rgb(173, 85, 8),
        format_line: rgb(231, 44, 16),
        progress_done: [rgb(239, 32, 16), rgb(239, 32, 16)],
        progress_left: [rgb(107, 52, 8), rgb(107, 52, 8)],
        progress_zone: rgb(181, 85, 0),
    },
];

static CURRENT: AtomicUsize = AtomicUsize::new(1);

/// Change de palette. Les images suivent à part, voir `Pack::set_theme`.
pub fn set(index: usize) {
    CURRENT.store(index.min(PALETTES.len() - 1), Ordering::Relaxed);
}

pub fn palette() -> &'static Palette {
    &PALETTES[CURRENT.load(Ordering::Relaxed)]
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
