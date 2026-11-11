//! Rétroéclairage de l'écran, piloté par un PWM.
//!
//! L'écran garde son image quand le rétroéclairage s'éteint : pour le rallumer, il suffit
//! de relancer le PWM. Valeurs relevées sur le firmware d'origine.
use crate::reg;

const BASE: u32 = 0x400F_0000;
const COUNTER: u32 = BASE;
const PERIOD: u32 = BASE + 0x04;
const DUTY: u32 = BASE + 0x08;
const CONTROL: u32 = BASE + 0x0C;
const PERIOD_VALUE: u32 = 0x12C0;
const RUNNING: u32 = 0x1_0003;
const STOPPED: u32 = 0x1_0002;

/// Les cinq niveaux du menu, du premier au dernier. Le dernier est bien hors de la suite.
const LEVELS: [u32; 5] = [0xD20, 0x870, 0x690, 0x3C0, 0xFF0];

/// Mise en route du PWM, relevée sur l'origine quand elle allume l'écran (1,53 s) : la broche
/// GPIO2.4 passe du GPIO à la sortie du PWM, l'horloge du PWM s'ouvre et son reset est
/// pulsé. L'émulateur ignore ces trois points ; sans eux, le vrai lecteur resterait sombre.
const SETUP: &[(u32, u32)] = &[
    (0x5001_0040, 0x0300_0100), // GPIO2.4 : fonction PWM
    (0x4018_00A4, 0x0001_0000), // horloge du PWM
    (0x4018_00C4, 0x0080_0080), // reset du PWM
    (0x4018_00C4, 0x0080_0000),
];

/// Allume au niveau `level` du menu, à partir de 0.
pub fn on(level: usize) {
    for (address, value) in SETUP {
        reg::write(*address, *value);
    }
    reg::write(COUNTER, 0);
    reg::write(PERIOD, PERIOD_VALUE);
    reg::write(DUTY, LEVELS[level.min(LEVELS.len() - 1)]);
    reg::write(CONTROL, RUNNING);
}

/// Éteint. La musique et le reste du lecteur continuent.
pub fn off() {
    reg::write(CONTROL, STOPPED);
}
