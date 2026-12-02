//! Repères de démarrage pour un vrai lecteur dont l'écran reste noir (fonction `etapes`).
//!
//! 1 : chargeur quitté, alimentation tenue ; 2 à 8 : dans `board::init` (voir `MARKS` dans
//! `sdk/src/board.rs`) ; ensuite le rétroéclairage s'allume pour de bon, puis l'écran.
//!
//! `reached(n)` fait clignoter n fois le rétroéclairage, broche GPIO2.4 en sortie simple, puis
//! laisse une pause sombre et rend la broche au PWM. Compter les groupes de clignotements
//! dit jusqu'où la mise en route est allée. Aucune dépendance au temps du SDK (SysTick peut
//! ne pas tourner) : les attentes sont des boucles, calibrées sur la fréquence supposée.
use core::arch::asm;
use minirust_sdk::reg;

const GPIO2_DATA: u32 = 0x5003_0000;
const GPIO2_DIRECTION: u32 = 0x5003_0004;
const GRF_GPIO2_LOW: u32 = 0x5001_0040;
const AS_GPIO: u32 = 0x0300_0000;
const AS_PWM: u32 = 0x0300_0100;
const CRU_GATES: u32 = 0x4018_0080;
const GATE_REGISTERS: u32 = 10;
const LIGHT: u32 = 1 << 4;
const ON_MS: u32 = 300;
const OFF_MS: u32 = 400;
const PAUSE_MS: u32 = 2000;

/// Boucle d'environ `ms` millisecondes à `mhz` MHz (une itération ≈ 4 cycles).
fn spin(ms: u32, mhz: u32) {
    let mut left = ms * mhz * 250;
    while left != 0 {
        unsafe { asm!("nop") };
        left -= 1;
    }
}

/// Ouvre toutes les portes d'horloge, comme la sonde qui a clignoté : à n'appeler qu'avant
/// `board::init`, qui les remet ensuite comme l'origine.
pub fn open_clocks() {
    for i in 0..GATE_REGISTERS {
        reg::write(CRU_GATES + 4 * i, 0xFFFF_0000);
    }
}

/// `n` clignotements, puis une pause sombre. `mhz` : fréquence du cœur à ce moment.
pub fn reached(n: u32, mhz: u32) {
    reg::write(GRF_GPIO2_LOW, AS_GPIO);
    reg::modify(GPIO2_DIRECTION, |d| d | LIGHT);
    for _ in 0..n {
        reg::modify(GPIO2_DATA, |d| d | LIGHT);
        spin(ON_MS, mhz);
        reg::modify(GPIO2_DATA, |d| d & !LIGHT);
        spin(OFF_MS, mhz);
    }
    spin(PAUSE_MS, mhz);
    reg::write(GRF_GPIO2_LOW, AS_PWM);
}
