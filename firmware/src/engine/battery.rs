//! Niveau de la batterie, d'après sa tension. Seuils relevés sur le firmware d'origine.
use core::sync::atomic::{AtomicU8, Ordering};
use minirust_sdk::{adc, clock, usb};

/// Tensions au-dessus desquelles l'icône gagne un cran, en millivolts.
const LEVELS_MV: [u32; 4] = [3460, 3540, 3640, 3830];
/// Sous cette tension, le lecteur s'éteint pour protéger la batterie.
const EMPTY_MV: u32 = 3440;
const READ_EVERY_MS: u32 = 1000;
/// Lectures basses de suite avant d'éteindre : une pointe de consommation ne compte pas.
const LOW_READINGS: u32 = 3;
/// Poids de l'ancienne moyenne, sur `SMOOTHING + 1` : la tension bouge avec la charge.
const SMOOTHING: u32 = 3;

static LEVEL: AtomicU8 = AtomicU8::new(LEVELS_MV.len() as u8);

/// Niveau courant, de 0 à 4.
pub fn level() -> u8 {
    LEVEL.load(Ordering::Relaxed)
}

#[derive(Default)]
pub struct Battery {
    average_mv: u32,
    low_readings: u32,
    next_read: u32,
}

impl Battery {
    /// À appeler souvent. Renvoie vrai quand la batterie est vide et qu'il faut s'éteindre.
    pub fn poll(&mut self) -> bool {
        let now = clock::now_ms();
        if now.wrapping_sub(self.next_read) as i32 <= 0 {
            return false;
        }
        self.next_read = now + READ_EVERY_MS;
        let reading = adc::battery_mv();
        self.average_mv = if self.average_mv == 0 { reading } else { (self.average_mv * SMOOTHING + reading) / (SMOOTHING + 1) };
        let level = LEVELS_MV.iter().filter(|mv| self.average_mv > **mv).count() as u8;
        LEVEL.store(level, Ordering::Relaxed);
        self.low_readings = if self.average_mv < EMPTY_MV && !usb::cable() { self.low_readings + 1 } else { 0 };
        self.low_readings >= LOW_READINGS
    }
}
