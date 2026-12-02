//! Une ligne de texte à composer, sans allocation : texte, nombres décimaux et hexadécimaux.
use super::font;
use minirust_sdk::display::WIDTH;

/// Caractères qui tiennent sur la largeur de l'écran.
pub const MAX_CHARS: usize = (WIDTH / font::ADVANCE) as usize;
const HEX_DIGITS: &[u8; 16] = b"0123456789ABCDEF";

pub struct Line {
    chars: [u8; MAX_CHARS],
    len: usize,
}

impl Line {
    pub fn new() -> Line {
        Line { chars: [b' '; MAX_CHARS], len: 0 }
    }

    fn push(&mut self, c: u8) {
        if self.len < MAX_CHARS {
            self.chars[self.len] = c;
            self.len += 1;
        }
    }

    pub fn text(mut self, text: &str) -> Line {
        for c in text.bytes() {
            self.push(c);
        }
        self
    }

    pub fn decimal(mut self, mut value: u32) -> Line {
        let mut digits = [0u8; 10];
        let mut count = 0;
        loop {
            digits[count] = b'0' + (value % 10) as u8;
            count += 1;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        for digit in digits[..count].iter().rev() {
            self.push(*digit);
        }
        self
    }

    /// Huit chiffres hexadécimaux, précédés de `0X`.
    pub fn hex(mut self, value: u32) -> Line {
        self = self.text("0X");
        for shift in (0..8).rev() {
            self.push(HEX_DIGITS[(value >> (shift * 4) & 0xF) as usize]);
        }
        self
    }

    /// Une fréquence en Hz, en mégahertz avec un chiffre après la virgule.
    pub fn megahertz(self, hz: u32) -> Line {
        let tenths = (hz + 50_000) / 100_000;
        self.decimal(tenths / 10).text(".").decimal(tenths % 10).text(" MHZ")
    }

    /// Une taille en octets, en Ko.
    pub fn kilobytes(self, bytes: u32) -> Line {
        self.decimal(bytes / 1024).text(" KO")
    }

    /// Dessine la ligne, complétée d'espaces jusqu'au bord droit.
    pub fn draw(&self, x: u16, y: u16, ink: u16, paper: u16) {
        for (index, c) in self.chars.iter().enumerate() {
            font::draw_char(*c, x + index as u16 * font::ADVANCE, y, ink, paper);
        }
    }
}
