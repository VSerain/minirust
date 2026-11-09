//! Grande horloge à volets, aussi utilisée comme économiseur d'écran.
use crate::engine::time::DateTime;
use crate::resources::texts::Label;
use crate::resources::{Image, Text};
use crate::ui::components::{background, text};
use crate::ui::context::Context;
use crate::ui::gestures::Gesture;
use echo_sdk::display::WIDTH;

const DATE_Y: u16 = 15;
const DIGITS_Y: u16 = 72;
const DIGIT_X: [u16; 4] = [60, 102, 182, 224];
const DATE_COLOR: u16 = 0xFFFF;
const FIRST_WEEKDAY: u16 = 132;

fn push_padded(label: &mut Label, value: u32, digits: u32) {
    for place in (0..digits).rev() {
        label.push(b'0' as u16 + (value / 10u32.pow(place) % 10) as u16);
    }
}

fn draw_date(ctx: &mut Context, now: DateTime) {
    let mut line = Label::EMPTY;
    push_padded(&mut line, now.year as u32, 4);
    line.push(b'-' as u16);
    push_padded(&mut line, now.month as u32, 2);
    line.push(b'-' as u16);
    push_padded(&mut line, now.day as u32, 2);
    line.push(b' ' as u16);
    line.push(b' ' as u16);
    for c in ctx.text(Text(FIRST_WEEKDAY + now.weekday() as u16)).as_slice() {
        line.push(*c);
    }
    text::draw_centered(0, WIDTH, DATE_Y, line.as_slice(), DATE_COLOR);
}

fn draw_digits(ctx: &mut Context, now: DateTime) {
    let digits = [now.hour / 10, now.hour % 10, now.minute / 10, now.minute % 10];
    for (digit, x) in digits.into_iter().zip(DIGIT_X) {
        ctx.pack.draw(Image::ClockDigit(digit), x, DIGITS_Y);
    }
}

/// Montre l'heure jusqu'à la prochaine touche.
pub fn run(ctx: &mut Context) {
    ctx.absorb_keys();
    let mut now = ctx.wall_clock.now();
    background::draw(&mut ctx.pack, Image::ClockBackground);
    draw_date(ctx, now);
    draw_digits(ctx, now);
    loop {
        if let Some(Gesture::Down(_)) = ctx.gesture() {
            break;
        }
        let current = ctx.wall_clock.now();
        if (current.hour, current.minute) != (now.hour, now.minute) {
            if current.day != now.day {
                background::draw(&mut ctx.pack, Image::ClockBackground);
                draw_date(ctx, current);
            }
            draw_digits(ctx, current);
            now = current;
        }
    }
    ctx.absorb_keys();
}
