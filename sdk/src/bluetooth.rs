//! Module Bluetooth, sur UART1. Il a sa propre pile : le SoC échange seulement de courtes
//! trames avec lui. Le protocole est décrit dans `docs/HARDWARE_API.md`.
use crate::gpio::Pin;
use crate::reg;

/// Lectures du statut avant d'abandonner une trame.
const SEND_POLL_LIMIT: u32 = 100_000;
const POWER: Pin = Pin::new(2, 7);
const BASE: u32 = 0x400B_0000;
const DATA: u32 = BASE;
const INTERRUPTS: u32 = BASE + 0x04;
const LINE_CONTROL: u32 = BASE + 0x0C;
const LINE_STATUS: u32 = BASE + 0x14;
const DIVISOR_ACCESS: u32 = 0x83;
const EIGHT_BITS: u32 = 0x03;
/// Diviseur relevé sur le firmware d'origine.
const DIVISOR: u32 = 0x0D;
const DATA_READY: u32 = 1;
const TX_EMPTY: u32 = 1 << 5;

/// Allume le module et prépare la liaison, ou coupe le module.
pub fn power(on: bool) {
    if on {
        reg::write(LINE_CONTROL, DIVISOR_ACCESS);
        reg::write(DATA, DIVISOR);
        reg::write(INTERRUPTS, 0);
        reg::write(LINE_CONTROL, EIGHT_BITS);
    }
    POWER.output(on);
}

/// Envoie une trame.
pub fn send(bytes: &[u8]) {
    for byte in bytes {
        // Un module muet ou absent perd la trame au lieu de figer le lecteur.
        if !(0..SEND_POLL_LIMIT).any(|_| reg::read(LINE_STATUS) & TX_EMPTY != 0) {
            return;
        }
        reg::write(DATA, *byte as u32);
    }
}

/// Prochain octet reçu, s'il y en a un.
pub fn receive() -> Option<u8> {
    (reg::read(LINE_STATUS) & DATA_READY != 0).then(|| reg::read(DATA) as u8)
}
