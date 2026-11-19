//! Lignes de liste, dans le panneau gauche ou droit du fond de liste.
use super::marquee::{Background, Zone};
use super::text;
use crate::resources::glyphs::Font;
use crate::resources::{Image, Pack};
use crate::ui::render::Dirty;
use crate::ui::theme::*;
use echo_sdk::display::{self, Rect};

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

/// Ce qu'une `ListView` affiche : ses lignes, dessinées à la demande.
pub trait Rows {
    fn count(&self) -> usize;
    /// Dessine l'élément `index` à la ligne `row` du panneau, sur son fond (barre ou fond
    /// d'écran, déjà peint).
    fn draw(&self, pack: &mut Pack, panel: Panel, row: usize, index: usize, selected: bool);
}

/// Une liste paginée dans un panneau, pour le moteur de rendu : elle sait quelles lignes
/// redessiner quand le curseur bouge.
pub struct ListView {
    pub panel: Panel,
    pub cursor: usize,
}

impl ListView {
    pub const fn new(panel: Panel, cursor: usize) -> ListView {
        ListView { panel, cursor }
    }

    /// Les six lignes du panneau.
    pub fn area(&self) -> Rect {
        let (_, x, width) = self.panel.bar();
        Rect::new(x, FIRST_BAR, width, BAR_HEIGHT * VISIBLE_ROWS as u16)
    }

    pub fn row_area(&self, row: usize) -> Rect {
        let (_, x, width) = self.panel.bar();
        Rect::new(x, bar_y(row), width, BAR_HEIGHT)
    }

    /// Déplace le curseur. Sur la même page, seules l'ancienne et la nouvelle ligne sont à
    /// redessiner : tout redessiner à chaque pas faisait clignoter la liste sur le vrai
    /// lecteur, et couper le son.
    pub fn move_to(&mut self, cursor: usize, dirty: &mut Dirty) {
        if same_page(self.cursor, cursor) {
            dirty.add(self.row_area(self.cursor % VISIBLE_ROWS));
            dirty.add(self.row_area(cursor % VISIBLE_ROWS));
        } else {
            dirty.add(self.area());
        }
        self.cursor = cursor;
    }

    /// Dessine les lignes de la page du curseur qui touchent la zone à refaire.
    pub fn draw(&self, pack: &mut Pack, rows: &dyn Rows) {
        let clip = display::clip().unwrap_or(Rect::SCREEN);
        let first = page_start(self.cursor);
        for row in 0..VISIBLE_ROWS {
            let index = first + row;
            if index >= rows.count() || !self.row_area(row).touches(clip) {
                continue;
            }
            let selected = index == self.cursor;
            if selected {
                draw_empty(pack, self.panel, row, RowState::Selected);
            }
            rows.draw(pack, self.panel, row, index, selected);
        }
    }
}

/// Une `ListView` et ses lignes, vues comme un composant le temps d'un rendu.
pub struct ListLayer<'a> {
    pub view: &'a ListView,
    pub rows: &'a dyn Rows,
}

impl crate::ui::render::Component for ListLayer<'_> {
    fn area(&self) -> Rect {
        self.view.area()
    }

    fn draw(&self, pack: &mut Pack) {
        self.view.draw(pack, self.rows);
    }
}

/// Le cadre commun des écrans de liste : fond des listes et barre d'état avec un titre.
pub struct ListFrame {
    backdrop: crate::ui::components::background::Backdrop,
    pub status: crate::ui::components::status_bar::StatusBar,
}

impl ListFrame {
    pub fn new(ctx: &crate::ui::context::Context, title: crate::resources::texts::Label) -> ListFrame {
        ListFrame {
            backdrop: crate::ui::components::background::Backdrop(Image::ListBackground),
            status: crate::ui::components::status_bar::StatusBar { volume: ctx.settings.volume, title, playing: ctx.player.is_active() },
        }
    }

    /// Reprend volume et lecture, qui ont pu changer pendant un autre écran.
    pub fn refresh(&mut self, ctx: &crate::ui::context::Context) {
        self.status.volume = ctx.settings.volume;
        self.status.playing = ctx.player.is_active();
    }

    pub fn layers(&self, visit: &mut dyn FnMut(&dyn crate::ui::render::Component)) {
        visit(&self.backdrop);
        visit(&self.status);
    }
}

/// Libellés de la page affichée d'une liste, lus d'avance : un composant ne lit rien en se
/// dessinant (titres, noms de fichiers, textes des menus).
pub struct PageLabels {
    pub first: usize,
    pub labels: [crate::resources::texts::Label; VISIBLE_ROWS],
}

impl PageLabels {
    pub const fn new() -> PageLabels {
        PageLabels { first: 0, labels: [crate::resources::texts::Label::EMPTY; VISIBLE_ROWS] }
    }

    /// Relit la page qui contient `cursor`, pour `count` éléments.
    pub fn load(&mut self, cursor: usize, count: usize, mut label: impl FnMut(usize) -> crate::resources::texts::Label) {
        self.first = page_start(cursor);
        for row in 0..VISIBLE_ROWS {
            let index = self.first + row;
            self.labels[row] = if index < count { label(index) } else { crate::resources::texts::Label::EMPTY };
        }
    }

    /// Libellé de l'élément `index`, s'il est dans la page.
    pub fn get(&self, index: usize) -> &crate::resources::texts::Label {
        &self.labels[(index - self.first).min(VISIBLE_ROWS - 1)]
    }
}
