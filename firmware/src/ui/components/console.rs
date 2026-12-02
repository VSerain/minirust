//! Console de texte : des lignes l'une sous l'autre, en police intégrée, sur fond noir.
use crate::resources::console_font::{draw_char, ADVANCE, LINE_HEIGHT};
use minirust_sdk::display::{self, HEIGHT, WIDTH};

const MARGIN: u16 = 2;
pub const COLUMNS: usize = ((WIDTH - 2 * MARGIN) / ADVANCE) as usize;
const ROWS: u16 = (HEIGHT - 2 * MARGIN) / LINE_HEIGHT;
const PAPER: u16 = display::rgb(0, 0, 0);

/// Une ligne en construction, chaque caractère avec sa couleur.
pub struct Line {
    chars: [u8; COLUMNS],
    inks: [u16; COLUMNS],
    len: usize,
}

impl Line {
    pub fn new() -> Line {
        Line { chars: [b' '; COLUMNS], inks: [0; COLUMNS], len: 0 }
    }

    pub fn text(mut self, text: &str, ink: u16) -> Line {
        for byte in text.bytes() {
            if self.len == COLUMNS {
                break;
            }
            self.chars[self.len] = byte;
            self.inks[self.len] = ink;
            self.len += 1;
        }
        self
    }

    /// Un nombre, complété à gauche par des espaces jusqu'à `width` chiffres.
    pub fn number(self, value: u32, width: usize, ink: u16) -> Line {
        let mut digits = [b' '; 10];
        let mut n = value;
        let mut used = 0;
        loop {
            digits[9 - used] = b'0' + (n % 10) as u8;
            used += 1;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        let shown = used.max(width).min(10);
        let text = core::str::from_utf8(&digits[10 - shown..]).unwrap_or("");
        self.text(text, ink)
    }

    /// Un nombre en hexadécimal, sur `digits` chiffres.
    pub fn hex(self, value: u32, digits: usize, ink: u16) -> Line {
        let mut text = [b'0'; 8];
        let digits = digits.min(8);
        for i in 0..digits {
            let nibble = (value >> (4 * (digits - 1 - i))) & 0xF;
            text[i] = b"0123456789ABCDEF"[nibble as usize];
        }
        self.text(core::str::from_utf8(&text[..digits]).unwrap_or(""), ink)
    }
}

/// L'écran tenu comme une console : chaque ligne s'écrit sous la précédente.
pub struct Console {
    row: u16,
}

impl Console {
    /// Écran noir, curseur en haut.
    pub fn new() -> Console {
        display::clear(PAPER);
        Console { row: 0 }
    }

    pub fn print(&mut self, line: &Line) {
        if self.row == ROWS {
            display::clear(PAPER);
            self.row = 0;
        }
        let y = MARGIN + self.row * LINE_HEIGHT;
        for i in 0..line.len {
            draw_char(line.chars[i], MARGIN + i as u16 * ADVANCE, y, line.inks[i], PAPER);
        }
        self.row += 1;
    }
}
