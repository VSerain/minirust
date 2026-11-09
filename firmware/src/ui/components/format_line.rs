//! Ligne bleue de l'écran de lecture : « FLAC|44KHZ|16bit|0912kbps ».
use super::text;
use crate::engine::playback::stream::Stream;
use crate::resources::glyphs::Font;
use crate::resources::texts::Label;
use crate::ui::theme;
use echo_sdk::display::WIDTH;

const Y: u16 = 118;
const COVER_CENTER_X: u16 = 241;
const COVER_Y: u16 = 124;
const BITRATE_DIGITS: u32 = 4;

fn push_ascii(label: &mut Label, text: &[u8]) {
    for byte in text {
        label.push(*byte as u16);
    }
}

fn push_number(label: &mut Label, value: u32) {
    let mut digits = [0u16; 10];
    for digit in text::number(value, &mut digits) {
        label.push(*digit);
    }
}

fn push_padded(label: &mut Label, value: u32, digits: u32) {
    for place in (0..digits).rev() {
        label.push(b'0' as u16 + (value / 10u32.pow(place) % 10) as u16);
    }
}

/// `cover` : disposition avec pochette, où la ligne est à droite.
pub fn draw(stream: &Stream, cover: bool) {
    let mut line = Label::EMPTY;
    push_ascii(&mut line, stream.format().name());
    push_ascii(&mut line, b"|");
    push_number(&mut line, stream.hertz() / 1000);
    push_ascii(&mut line, b"KHZ|");
    push_number(&mut line, stream.bits());
    push_ascii(&mut line, b"bit|");
    push_padded(&mut line, stream.bitrate(), BITRATE_DIGITS);
    push_ascii(&mut line, b"kbps");
    let width = text::width_in(Font::Small, line.as_slice());
    let (x, y) = if cover { (COVER_CENTER_X - width / 2, COVER_Y) } else { ((WIDTH - width) / 2, Y) };
    text::draw_in(Font::Small, x, y, line.as_slice(), theme::palette().format_line, WIDTH);
}
