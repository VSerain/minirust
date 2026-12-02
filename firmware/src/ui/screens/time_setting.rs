//! Réglage de la date et de l'heure : six cases. Menu passe à la case suivante, plus et moins
//! changent sa valeur, et Lecture valide.
use crate::engine::time::{days_in_month, DateTime};
use crate::resources::glyphs::Font;
use crate::resources::{Image, Pack};
use crate::ui::components::background::Backdrop;
use crate::ui::components::text;
use crate::ui::context::Context;
use crate::ui::gestures::Gesture;
use crate::ui::navigator::{self, Event, Nav, Screen};
use crate::ui::render::{Component, Dirty, Layers};
use minirust_sdk::display::{self, rgb, Rect};
use minirust_sdk::keys::Key;

const FIELDS: usize = 6;
const BOX_X: [u16; 3] = [83, 141, 199];
const BOX_Y: [u16; 2] = [19, 92];
const BOX_SIZE: u16 = 40;
const VALUE_TOP: u16 = 12;
const ARROW_OFFSET_X: u16 = 11;
const ARROW_HEIGHT: u16 = 9;
const SELECTED: u16 = rgb(239, 89, 90);
const VALUE_COLOR: u16 = 0xFFFF;
const MIN_YEAR: i32 = 2000;
const MAX_YEAR: i32 = 2099;

fn value_of(date: &DateTime, field: usize) -> u32 {
    match field {
        0 => date.year as u32,
        1 => date.month as u32,
        2 => date.day as u32,
        3 => date.hour as u32,
        4 => date.minute as u32,
        _ => date.second as u32,
    }
}

/// Change une case, en bouclant dans ses limites.
fn change(date: &mut DateTime, field: usize, step: i32) {
    let wrap = |value: i32, low: i32, high: i32| low + (value - low).rem_euclid(high - low + 1);
    match field {
        0 => date.year = wrap(date.year as i32 + step, MIN_YEAR, MAX_YEAR) as u16,
        1 => date.month = wrap(date.month as i32 + step, 1, 12) as u8,
        2 => date.day = wrap(date.day as i32 + step, 1, days_in_month(date.year, date.month) as i32) as u8,
        3 => date.hour = wrap(date.hour as i32 + step, 0, 23) as u8,
        4 => date.minute = wrap(date.minute as i32 + step, 0, 59) as u8,
        _ => date.second = wrap(date.second as i32 + step, 0, 59) as u8,
    }
    // Un 31 n'existe pas dans tous les mois.
    date.day = date.day.min(days_in_month(date.year, date.month));
}

/// Une case : sa valeur, et en rouge avec sa flèche quand on la règle.
struct Field {
    index: usize,
    value: u32,
    selected: bool,
}

impl Component for Field {
    fn area(&self) -> Rect {
        let (x, y) = (BOX_X[self.index % 3], BOX_Y[self.index / 3]);
        Rect::new(x, y - ARROW_HEIGHT, BOX_SIZE, BOX_SIZE + ARROW_HEIGHT)
    }

    fn draw(&self, pack: &mut Pack) {
        let (x, y) = (BOX_X[self.index % 3], BOX_Y[self.index / 3]);
        if self.selected {
            display::fill(x, y, BOX_SIZE, BOX_SIZE, SELECTED);
            pack.draw(Image::TimeArrow, x + ARROW_OFFSET_X, y - ARROW_HEIGHT);
        }
        let mut digits = [0u16; 10];
        let mut padded = [b'0' as u16; 2];
        let number = text::number(self.value, &mut digits);
        let label: &[u16] = if number.len() == 1 {
            padded[1] = number[0];
            &padded
        } else {
            number
        };
        let width = text::width_in(Font::Ui, label);
        text::draw_in(Font::Ui, x + (BOX_SIZE - width) / 2, y + VALUE_TOP, label, VALUE_COLOR, x + BOX_SIZE);
    }
}

struct TimeScreen {
    backdrop: Backdrop,
    date: DateTime,
    fields: [Field; FIELDS],
    selected: Option<usize>,
}

impl Layers for TimeScreen {
    fn layers(&self, visit: &mut dyn FnMut(&dyn Component)) {
        visit(&self.backdrop);
        for field in &self.fields {
            visit(field);
        }
    }
}

impl Screen for TimeScreen {
    fn event(&mut self, ctx: &mut Context, event: Event, dirty: &mut Dirty) -> Nav {
        let Event::Gesture(gesture) = event else { return Nav::Stay };
        let before = self.selected;
        let step = match gesture {
            Gesture::Click(Key::Menu) => {
                self.selected = Some(before.map_or(0, |field| (field + 1) % FIELDS));
                0
            }
            Gesture::Long(Key::Menu) => {
                self.selected = Some(before.map_or(FIELDS - 1, |field| (field + FIELDS - 1) % FIELDS));
                0
            }
            Gesture::Down(Key::Plus) | Gesture::Repeat(Key::Plus) => 1,
            Gesture::Down(Key::Minus) | Gesture::Repeat(Key::Minus) => -1,
            Gesture::Click(Key::Play) => {
                ctx.wall_clock.set(self.date.to_seconds());
                ctx.settings.clock_seconds = self.date.to_seconds();
                ctx.settings.save();
                return Nav::Close;
            }
            Gesture::Click(Key::Back) => return Nav::Close,
            _ => return Nav::Stay,
        };
        if let Some(previous) = before.filter(|_| before != self.selected) {
            self.fields[previous].selected = false;
            dirty.add(self.fields[previous].area());
        }
        // Comme avant, seule la case réglée est redessinée : un jour ramené dans le mois
        // (31 en avril) ne se voit qu'en passant sur sa case.
        if let Some(field) = self.selected {
            if step != 0 {
                change(&mut self.date, field, step);
            }
            self.fields[field].value = value_of(&self.date, field);
            self.fields[field].selected = true;
            dirty.add(self.fields[field].area());
        }
        Nav::Stay
    }
}

/// Ouvre l'écran. Lecture enregistre la nouvelle heure, Retour l'abandonne.
pub fn run(ctx: &mut Context) {
    ctx.absorb_keys();
    let date = DateTime { second: 0, ..ctx.wall_clock.now() };
    let mut screen = TimeScreen {
        backdrop: Backdrop(Image::TimeBackground),
        date,
        fields: core::array::from_fn(|index| Field { index, value: value_of(&date, index), selected: false }),
        selected: None,
    };
    navigator::run(ctx, &mut screen);
    ctx.absorb_keys();
}
