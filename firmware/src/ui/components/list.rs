//! Lignes de liste, dans le panneau gauche ou droit du fond de liste.
use super::marquee::{Background, Zone};
use super::text;
use crate::resources::glyphs::Font;
use crate::resources::{Image, Pack};
use crate::ui::theme::*;

/// Haut d'une ligne dans le fond : la barre de sélection y commence.
const FIRST_BAR: u16 = 23;
const BAR_HEIGHT: u16 = 24;
const LEFT_BAR_X: u16 = 4;
const LEFT_BAR_WIDTH: u16 = 129;
const RIGHT_BAR_X: u16 = 137;
const RIGHT_BAR_WIDTH: u16 = 180;

#[derive(Clone, Copy)]
pub enum Panel {
    Left,
    Right,
}

impl Panel {
    fn x(self) -> u16 {
        match self {
            Panel::Left => 5,
            Panel::Right => 139,
        }
    }

    fn width(self) -> u16 {
        match self {
            Panel::Left => 127,
            Panel::Right => 176,
        }
    }

    fn bar(self) -> (Image, u16, u16) {
        match self {
            Panel::Left => (Image::SelectionLeft, LEFT_BAR_X, LEFT_BAR_WIDTH),
            Panel::Right => (Image::SelectionRight, RIGHT_BAR_X, RIGHT_BAR_WIDTH),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RowState {
    Normal,
    Selected,
}

fn row_y(row: usize) -> u16 {
    FIRST_ROW + row as u16 * ROW_STEP
}

fn bar_y(row: usize) -> u16 {
    FIRST_BAR + row as u16 * BAR_HEIGHT
}

/// Peint le fond d'une ligne : la barre de sélection, ou le fond d'écran d'origine.
pub fn draw_empty(pack: &mut Pack, panel: Panel, row: usize, state: RowState) {
    let (bar, x, width) = panel.bar();
    let y = bar_y(row);
    match state {
        RowState::Selected => pack.draw(bar, x, y),
        RowState::Normal => pack.draw_part(Image::ListBackground, x, y, width, BAR_HEIGHT),
    };
}

/// Efface tout le panneau : les six lignes d'un coup, sans le reste de l'écran.
pub fn clear_panel(pack: &mut Pack, panel: Panel) {
    let (_, x, width) = panel.bar();
    pack.draw_part(Image::ListBackground, x, FIRST_BAR, width, BAR_HEIGHT * VISIBLE_ROWS as u16);
}

/// Vrai si passer de la ligne `previous` à `cursor` garde la même page : seules ces deux
/// lignes sont alors à redessiner. Tout redessiner à chaque pas prenait plusieurs centaines
/// de ms sur le vrai lecteur : la liste clignotait, et le son coupait.
pub fn same_page(previous: usize, cursor: usize) -> bool {
    page_start(previous) == page_start(cursor)
}

/// Dessine une ligne à la position `row` du panneau.
pub fn draw_row(pack: &mut Pack, panel: Panel, row: usize, label: &[u16], color: u16, state: RowState) {
    draw_empty(pack, panel, row, state);
    let (x, width, y) = (panel.x(), panel.width(), row_y(row));
    text::draw(x + ROW_PADDING_X, y + ROW_PADDING_Y, label, color, x + width);
}

/// Dessine une image dans une ligne, à `offset` pixels de son bord gauche.
pub fn draw_image(pack: &mut Pack, panel: Panel, row: usize, offset: u16, image: Image) {
    pack.draw(image, panel.x() + offset, row_y(row));
}

/// Comme `draw_image`, en choisissant aussi la hauteur depuis le haut de la ligne.
pub fn draw_image_at(pack: &mut Pack, panel: Panel, row: usize, offset: u16, top: u16, image: Image) {
    pack.draw(image, panel.x() + offset, bar_y(row) + top);
}

/// Écrit dans une ligne sans repeindre son fond, à la suite de `offset` pixels.
pub fn append(panel: Panel, row: usize, offset: u16, label: &[u16], color: u16, width: u16) {
    let x = panel.x() + ROW_PADDING_X + offset;
    text::draw(x, row_y(row) + ROW_PADDING_Y, label, color, x + width);
}

/// Zone de texte défilant d'une ligne sélectionnée. Le fond est uni : on l'efface avec sa
/// couleur.
pub fn text_zone(panel: Panel, row: usize, offset: u16, width: u16) -> Zone {
    Zone {
        x: panel.x() + ROW_PADDING_X + offset,
        y: row_y(row) + ROW_PADDING_Y,
        width,
        color: palette().accent,
        font: Font::Ui,
        centered: false,
        background: Background::Color(palette().selection),
    }
}

/// Première ligne de la page qui contient `cursor` : les listes défilent page par page.
pub fn page_start(cursor: usize) -> usize {
    cursor / VISIBLE_ROWS * VISIBLE_ROWS
}
