//! Liste d'options à boutons radio, dans le panneau droit.
use super::list::{self, Panel, RowState};
use crate::resources::texts::Label;
use crate::resources::{Image, Pack};
use crate::ui::theme::{self, VISIBLE_ROWS};

const RADIO_X: u16 = 5;
const RADIO_TOP: u16 = 5;
const LABEL_OFFSET: u16 = 16;
const LABEL_WIDTH: u16 = 148;

/// Dessine les options. `selected` est la valeur enregistrée, `cursor` la ligne visée.
pub fn draw(pack: &mut Pack, count: usize, selected: usize, cursor: Option<usize>, label: impl Fn(usize) -> Label) {
    let target = cursor.unwrap_or(selected);
    let first = list::page_start(target);
    for (row, index) in (first..count.min(first + VISIBLE_ROWS)).enumerate() {
        let state = if cursor == Some(index) { RowState::Selected } else { RowState::Normal };
        list::draw_empty(pack, Panel::Right, row, state);
        let radio = Image::Radio { checked: index == selected, focused: cursor == Some(index) };
        list::draw_image_at(pack, Panel::Right, row, RADIO_X, RADIO_TOP, radio);
        list::append(Panel::Right, row, LABEL_OFFSET, label(index).as_slice(), theme::row_text(cursor == Some(index)), LABEL_WIDTH);
    }
}
