//! Grande horloge à volets, aussi utilisée comme économiseur d'écran. Premier écran porté
//! sur le moteur de rendu (`ui::render`) : fond, date et chiffres sont des composants.
use crate::engine::time::DateTime;
use crate::resources::glyphs::ROWS;
use crate::resources::texts::Label;
use crate::resources::{Image, Pack, Text};
use crate::ui::components::{background, text};
use crate::ui::context::Context;
use crate::ui::gestures::Gesture;
use crate::ui::render::{render, Component, Dirty};
use echo_sdk::display::{Rect, WIDTH};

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

/// Ligne de la date : « 2026-11-19  Jeudi ».
fn date_line(ctx: &Context, now: DateTime) -> Label {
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
    line
}

fn digits_of(now: DateTime) -> [u8; 4] {
    [now.hour / 10, now.hour % 10, now.minute / 10, now.minute % 10]
}

/// Le fond de l'horloge, plein écran.
struct Backdrop;

impl Component for Backdrop {
    fn area(&self) -> Rect {
        Rect::SCREEN
    }

    fn draw(&self, pack: &mut Pack) {
        background::draw(pack, Image::ClockBackground);
    }
}

/// La date, centrée en haut.
struct Date {
    line: Label,
}

impl Component for Date {
    fn area(&self) -> Rect {
        Rect::new(0, DATE_Y, WIDTH, ROWS as u16)
    }

    fn draw(&self, _pack: &mut Pack) {
        text::draw_centered(0, WIDTH, DATE_Y, self.line.as_slice(), DATE_COLOR);
    }
}

/// Un des quatre chiffres à volets.
struct Digit {
    value: u8,
    x: u16,
    size: (u16, u16),
}

impl Component for Digit {
    fn area(&self) -> Rect {
        Rect::new(self.x, DIGITS_Y, self.size.0, self.size.1)
    }

    fn draw(&self, pack: &mut Pack) {
        pack.draw(Image::ClockDigit(self.value), self.x, DIGITS_Y);
    }
}

struct Clock {
    backdrop: Backdrop,
    date: Date,
    digits: [Digit; 4],
}

impl Clock {
    fn new(ctx: &mut Context, now: DateTime) -> Clock {
        let size = ctx.pack.size(Image::ClockDigit(0)).unwrap_or((0, 0));
        let values = digits_of(now);
        Clock {
            backdrop: Backdrop,
            date: Date { line: date_line(ctx, now) },
            digits: core::array::from_fn(|i| Digit { value: values[i], x: DIGIT_X[i], size }),
        }
    }

    /// Du fond vers le dessus.
    fn layers(&self) -> [&dyn Component; 6] {
        let [a, b, c, d] = &self.digits;
        [&self.backdrop, &self.date, a, b, c, d]
    }

    /// Met l'heure à jour : seuls la date et les chiffres qui changent sont à redessiner.
    fn update(&mut self, ctx: &Context, before: DateTime, now: DateTime, dirty: &mut Dirty) {
        if now.day != before.day {
            self.date.line = date_line(ctx, now);
            dirty.add(self.date.area());
        }
        for (digit, value) in self.digits.iter_mut().zip(digits_of(now)) {
            if digit.value != value {
                digit.value = value;
                dirty.add(digit.area());
            }
        }
    }
}

/// Montre l'heure jusqu'à la prochaine touche.
pub fn run(ctx: &mut Context) {
    ctx.absorb_keys();
    let mut now = ctx.wall_clock.now();
    let mut clock = Clock::new(ctx, now);
    let mut dirty = Dirty::all();
    ctx.set_renderable(true);
    loop {
        render(&clock.layers(), &mut dirty, &mut ctx.pack);
        #[cfg(feature = "etapes")]
        if ctx.take_capture_request() {
            crate::ui::render::capture(&clock.layers(), &mut ctx.pack);
        }
        if let Some(Gesture::Down(_)) = ctx.gesture() {
            break;
        }
        let current = ctx.wall_clock.now();
        if (current.hour, current.minute) != (now.hour, now.minute) {
            clock.update(ctx, now, current, &mut dirty);
            now = current;
        }
    }
    ctx.set_renderable(false);
    ctx.absorb_keys();
}
