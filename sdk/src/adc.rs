//! Convertisseur analogique-numérique 10 bits (valeurs de 0 à 1023).
//!
//! Canal 0 : tension de la batterie. Canal 1 : l'échelle de résistances des
//! touches, où chaque bouton produit une tension différente (voir `keys`).
//! Pour lire : on choisit le canal, on lance la conversion, on attend, on lit.
use crate::reg;

const BASE: u32 = 0x400D_0000;
const RESULT: u32 = BASE;
const STATUS: u32 = BASE + 0x04;
const CONTROL: u32 = BASE + 0x08;
const CHANNEL_MASK: u32 = 0x7;
const POWER_ON: u32 = 1 << 3;
const START: u32 = 1 << 4;
/// Interruption de fin de conversion. Sans elle, le bit 6 ne monte jamais sur le vrai
/// lecteur : chaque lecture attendait jusqu'à `POLL_LIMIT` (~20 ms), et la boucle des écrans
/// perdait ainsi les deux tiers de son temps à lire les boutons. L'origine s'en sert pour
/// enchaîner ses conversions (interruption 20) ; ici elle reste coupée dans le NVIC, seul le
/// bit d'état compte.
const INTERRUPT_ENABLE: u32 = 1 << 5;
const INTERRUPT_STATUS: u32 = 1 << 6;
const BUSY: u32 = 1;
const RESULT_MASK: u32 = 0x3FF;
const POLL_LIMIT: u32 = 100_000;

pub const CHANNEL_BATTERY: u32 = 0;
pub const CHANNEL_KEYS: u32 = 1;

/// Effectue une conversion et attend son résultat.
pub fn read(channel: u32) -> u16 {
    let control = reg::read(CONTROL) & !(START | CHANNEL_MASK | INTERRUPT_STATUS);
    reg::write(CONTROL, control);
    reg::write(CONTROL, control | channel | POWER_ON | INTERRUPT_ENABLE | START);
    for _ in 0..POLL_LIMIT {
        if reg::read(STATUS) & BUSY == 0 && reg::read(CONTROL) & INTERRUPT_STATUS != 0 {
            break;
        }
    }
    (reg::read(RESULT) & RESULT_MASK) as u16
}

/// Tension batterie en millivolts (formule relevée dans le firmware d'origine).
pub fn battery_mv() -> u32 {
    read(CHANNEL_BATTERY) as u32 * 2 * 2500 / 1024
}
