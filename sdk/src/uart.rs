//! Port série de debug (compatible 16550).
//!
//! Sert à afficher des messages : dans l'émulateur ils apparaissent dans le
//! journal, sur le vrai lecteur il faudrait un adaptateur série.
use crate::reg;

const BASE: u32 = 0x400C_0000;
const THR: u32 = BASE;
const LSR: u32 = BASE + 0x14;
const THR_EMPTY: u32 = 1 << 5;

pub fn write_byte(byte: u8) {
    while reg::read(LSR) & THR_EMPTY == 0 {}
    reg::write(THR, byte as u32);
}

pub fn write_str(text: &str) {
    text.bytes().for_each(write_byte);
}
