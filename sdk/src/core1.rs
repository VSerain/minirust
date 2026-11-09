//! Second cœur, dédié au décodage audio.
//!
//! Il est tenu en reset jusqu'à ce que le cœur 0 ait copié son programme dans sa
//! RAM. Il démarre alors sur le vecteur placé au début de `CODE`.
use crate::reg;

/// Adresse du programme du cœur 1, avec sa pile et son point d'entrée au début.
pub const CODE: u32 = 0x0100_0000;
/// Adresse de ses données.
pub const DATA: u32 = 0x0102_0000;

/// Taille de sa RAM, à partir de `CODE`.
pub const RAM_BYTES: usize = 0x6_0000;

const CRU: u32 = 0x4018_0000;
const CLOCK_GATE_A: u32 = CRU + 0x8C;
const CLOCK_GATE_B: u32 = CRU + 0x90;
const RESET_A: u32 = CRU + 0xC8;
const RESET_B: u32 = CRU + 0xCC;
const GATE_A_OPEN: u32 = 0x0100_0000;
const GATE_B_OPEN: u32 = 0x1000_0000;
const RESET_RELEASE: u32 = 0x0004_0000;
const RESET_HOLD: u32 = 0x0004_0004;

/// Arrête le cœur 1. Sa RAM reste accessible.
pub fn hold() {
    reg::write(RESET_B, RESET_HOLD);
}

/// Démarre le cœur 1, avec les écritures faites par le firmware d'origine.
pub fn release() {
    reg::write(CLOCK_GATE_A, GATE_A_OPEN);
    reg::write(CLOCK_GATE_B, GATE_B_OPEN);
    reg::write(RESET_A, RESET_RELEASE);
    reg::write(RESET_B, RESET_RELEASE);
}
