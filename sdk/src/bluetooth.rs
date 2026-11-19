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

/// Broches, reset et horloges de l'UART1, relevés sur l'origine quand elle active le
/// Bluetooth (MINIV400, « Bluetooth activé »), dans son ordre. Sans eux, sur le vrai lecteur,
/// les broches du module restent de simples GPIO et l'horloge de l'UART1 coupée : nos trames
/// ne partaient pas et le module ne trouvait aucun appareil. L'émulateur, qui ignore broches
/// et horloges, marchait sans.
const POWER_UP: &[(u32, u32)] = &[
    // GPIO2.7 (alimentation du module) en GPIO.
    (0x5001_0040, 0xC000_0000),
    // GPIO2.8 et 2.9 en GPIO, puis l'aiguillage de l'UART1, puis les deux broches en fonction 1 :
    // TX et RX de l'UART1.
    (0x5001_0048, 0x000C_0000),
    (0x5001_0048, 0x0003_0000),
    (0x5001_00BC, 0x0200_0000),
    (0x5001_0048, 0x0003_0001),
    (0x5001_0048, 0x000C_0004),
    // Reset de l'UART1 (CRU 0xC0, bit 8), puis ses horloges (0x84 bit 13, 0xA0 bit 9).
    (0x4018_00C0, 0x0100_0100),
    (0x4018_00C0, 0x0100_0000),
    (0x4018_0084, 0x2000_0000),
    (0x4018_00A0, 0x0200_0000),
    // Horloge de l'UART : le quartz à 24 MHz, sans division. Avec le diviseur 13 :
    // 24 MHz / 16 / 13 = 115 200 bauds.
    (0x4018_0038, 0x00C0_0040),
    (0x4018_0038, 0x003F_0000),
];
/// Registres du contrôleur (DesignWare) réglés par l'origine : remise à zéro des FIFO, FIFO
/// activées (shadow), sans contrôle de flux ni seuils.
const RESET_FIFOS: u32 = 0x07;
const CLEAR_FIFOS: u32 = 0x06;
const SOFTWARE_RESET: u32 = BASE + 0x88;
const MODEM_CONTROL: u32 = BASE + 0x10;
const FIFO_ENABLE: u32 = BASE + 0x98;
const RX_TRIGGER: u32 = BASE + 0x9C;
const TX_TRIGGER: u32 = BASE + 0xA0;
const DMA_ACK: u32 = BASE + 0xA8;

/// Allume le module et prépare la liaison, ou coupe le module.
pub fn power(on: bool) {
    if on {
        for (address, value) in POWER_UP {
            reg::write(*address, *value);
        }
        reg::write(SOFTWARE_RESET, RESET_FIFOS);
        reg::write(INTERRUPTS, 0);
        reg::write(DMA_ACK, 1);
        reg::write(MODEM_CONTROL, 0);
        reg::write(FIFO_ENABLE, 1);
        reg::write(RX_TRIGGER, 0);
        reg::write(TX_TRIGGER, 0);
        reg::write(LINE_CONTROL, EIGHT_BITS);
        reg::write(LINE_CONTROL, DIVISOR_ACCESS);
        reg::write(DATA, DIVISOR);
        reg::write(INTERRUPTS, 0);
        reg::write(LINE_CONTROL, EIGHT_BITS);
        reg::write(SOFTWARE_RESET, CLEAR_FIFOS);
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
