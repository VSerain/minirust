//! Réglage de la date et de l'heure : six cases. Menu passe à la case suivante, plus et moins
//! changent sa valeur, et Lecture valide.
use crate::engine::time::{days_in_month, DateTime};
use crate::resources::glyphs::Font;
use crate::resources::Image;
use crate::ui::components::{background, text};
use crate::ui::context::Context;
use crate::ui::gestures::Gesture;
use echo_sdk::display::{self, rgb};
use echo_sdk::keys::Key;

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

fn draw_field(ctx: &mut Context, date: &DateTime, field: usize, selected: bool) {
    let (x, y) = (BOX_X[field % 3], BOX_Y[field / 3]);
    ctx.pack.draw_part(Image::TimeBackground, x, y - ARROW_HEIGHT, BOX_SIZE, BOX_SIZE + ARROW_HEIGHT);
    if selected {
        display::fill(x, y, BOX_SIZE, BOX_SIZE, SELECTED);
        ctx.pack.draw(Image::TimeArrow, x + ARROW_OFFSET_X, y - ARROW_HEIGHT);
    }
    let value = value_of(date, field);
    let mut digits = [0u16; 10];
    let mut padded = [b'0' as u16; 2];
    let number = text::number(value, &mut digits);
    let label: &[u16] = if number.len() == 1 {
        padded[1] = number[0];
        &padded
    } else {
        number
    };
    let width = text::width_in(Font::Ui, label);
    text::draw_in(Font::Ui, x + (BOX_SIZE - width) / 2, y + VALUE_TOP, label, VALUE_COLOR, x + BOX_SIZE);
}

fn draw(ctx: &mut Context, date: &DateTime, selected: Option<usize>) {
    background::draw(&mut ctx.pack, Image::TimeBackground);
    for field in 0..FIELDS {
        draw_field(ctx, date, field, selected == Some(field));
    }
}

/// Ouvre l'écran. Lecture enregistre la nouvelle heure, Retour l'abandonne.
pub fn run(ctx: &mut Context) {
    ctx.absorb_keys();
    let mut date = DateTime { second: 0, ..ctx.wall_clock.now() };
    let mut selected = None;
    draw(ctx, &date, selected);
    loop {
        let before = selected;
        let step = match ctx.gesture() {
            Some(Gesture::Click(Key::Menu)) => {
                selected = Some(selected.map_or(0, |field| (field + 1) % FIELDS));
                0
            }
            Some(Gesture::Long(Key::Menu)) => {
                selected = Some(selected.map_or(FIELDS - 1, |field| (field + FIELDS - 1) % FIELDS));
                0
            }
            Some(Gesture::Down(Key::Plus) | Gesture::Repeat(Key::Plus)) => 1,
            Some(Gesture::Down(Key::Minus) | Gesture::Repeat(Key::Minus)) => -1,
            Some(Gesture::Click(Key::Play)) => {
                ctx.wall_clock.set(date.to_seconds());
                ctx.settings.clock_seconds = date.to_seconds();
                ctx.settings.save();
                break;
            }
            Some(Gesture::Click(Key::Back)) => break,
            _ => continue,
        };
        if let Some(previous) = before.filter(|_| before != selected) {
            draw_field(ctx, &date, previous, false);
        }
        if let Some(field) = selected {
            if step != 0 {
                change(&mut date, field, step);
            }
            draw_field(ctx, &date, field, true);
        }
    }
    ctx.absorb_keys();
}
