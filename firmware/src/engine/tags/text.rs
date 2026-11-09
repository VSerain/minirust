//! Conversion des encodages rencontrés dans les tags vers l'UTF-16 de l'interface.
use crate::resources::texts::Label;

const BOM_LITTLE: [u8; 2] = [0xFF, 0xFE];
const BOM_BIG: [u8; 2] = [0xFE, 0xFF];

pub fn latin1(bytes: &[u8], out: &mut Label) {
    for b in bytes.iter().take_while(|b| **b != 0) {
        out.push(*b as u16);
    }
}

pub fn utf8(bytes: &[u8], out: &mut Label) {
    let mut at = 0;
    while at < bytes.len() && bytes[at] != 0 {
        let first = bytes[at] as u32;
        let (mut code, extra) = match first {
            0..=0x7F => (first, 0),
            0xC0..=0xDF => (first & 0x1F, 1),
            0xE0..=0xEF => (first & 0x0F, 2),
            0xF0..=0xF7 => (first & 0x07, 3),
            _ => (first, 0),
        };
        for b in bytes.iter().skip(at + 1).take(extra) {
            code = code << 6 | (*b as u32 & 0x3F);
        }
        at += 1 + extra;
        // Au-delà de 16 bits, la police n'a de toute façon rien à montrer.
        if code <= 0xFFFF {
            out.push(code as u16);
        }
    }
}

fn utf16(bytes: &[u8], out: &mut Label, decode: fn([u8; 2]) -> u16) {
    for pair in bytes.chunks_exact(2) {
        let code = decode([pair[0], pair[1]]);
        if code == 0 {
            return;
        }
        out.push(code);
    }
}

pub fn utf16_le(bytes: &[u8], out: &mut Label) {
    utf16(bytes, out, u16::from_le_bytes);
}

pub fn utf16_be(bytes: &[u8], out: &mut Label) {
    utf16(bytes, out, u16::from_be_bytes);
}

/// UTF-16 précédé d'une marque d'ordre des octets.
pub fn utf16_bom(bytes: &[u8], out: &mut Label) {
    match bytes.get(..2) {
        Some(mark) if mark == BOM_BIG => utf16_be(&bytes[2..], out),
        Some(mark) if mark == BOM_LITTLE => utf16_le(&bytes[2..], out),
        _ => utf16_le(bytes, out),
    }
}
