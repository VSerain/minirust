//! Mise en route de la carte : broches, horloges et PLL du système.
//!
//! Cette séquence vient du journal des accès du firmware d'origine, dans le même ordre, jusqu'à
//! sa première commande au stockage. L'émulateur n'en a pas besoin, le vrai SoC si : sans
//! elle, aucune horloge de périphérique ne tourne. Les valeurs sont des faits matériels.
//!
//! Dans les registres du CRU et du GRF, les 16 bits de poids fort disent quels bits changer.
use crate::reg;

const GPIO2_DATA: u32 = 0x5003_0000;
const GPIO2_DIRECTION: u32 = 0x5003_0004;
/// Broche qui maintient le lecteur allumé : aucune écriture ne doit la baisser.
const POWER_HOLD: u32 = 1 << 6;
const PLL_CONTROL: u32 = 0x4018_0004;
const PLL_LOCKED: u32 = 1 << 10;
const PLL_POLL_LIMIT: u32 = 1_000_000;

enum Step {
    Write(u32, u32),
    /// Attend que la PLL soit verrouillée.
    WaitPll,
}

const SEQUENCE: &[Step] = &[
    Step::Write(0x50010040, 0x00300000),
    Step::Write(0x50030004, 0x00000004),
    Step::Write(0x50030000, 0x00000000),
    Step::Write(0x50010040, 0xC0000000),
    Step::Write(0x50030004, 0x00000084),
    Step::Write(0x50030000, 0x00000000),
    Step::Write(0x50010048, 0x000C0000),
    Step::Write(0x50030004, 0x00020084),
    Step::Write(0x50030000, 0x00000000),
    Step::Write(0x50010048, 0x00030000),
    Step::Write(0x50030004, 0x00030084),
    Step::Write(0x50030000, 0x00000000),
    Step::Write(0x50010044, 0x30000000),
    Step::Write(0x50030004, 0x00034084),
    Step::Write(0x50030000, 0x00004000),
    Step::Write(0x50010040, 0x00030000),
    Step::Write(0x50030004, 0x00034085),
    Step::Write(0x50030000, 0x00004000),
    Step::Write(0x5002000C, 0x00000002),
    Step::Write(0x500100B8, 0x00010000),
    Step::Write(0x500100B4, 0x000E0002),
    Step::Write(0x50010098, 0x00040004),
    Step::Write(0x500100B4, 0x00010000),
    Step::Write(0x500100CC, 0x00010000),
    Step::Write(0x401800C0, 0xFFFFE67F),
    Step::Write(0x401800C4, 0xFFFFFE32),
    Step::Write(0x401800C8, 0x03FF00FF),
    Step::Write(0x401800CC, 0x00FF00D4),
    Step::Write(0x40180080, 0x7FFF1FA4),
    Step::Write(0x40180084, 0xFFFFCF9F),
    Step::Write(0x40180088, 0x00070007),
    Step::Write(0x4018008C, 0x03FF03FF),
    Step::Write(0x40180090, 0x1FFF1FFF),
    Step::Write(0x40180094, 0x07EF0606),
    Step::Write(0x4018009C, 0xFFFF4000),
    Step::Write(0x401800A0, 0xFFFFFCFE),
    Step::Write(0x401800A4, 0x01FF0004),
    Step::Write(0x40180004, 0x80008000),
    Step::Write(0x40180004, 0x40004000),
    Step::Write(0x40180008, 0x08000000),
    Step::Write(0x40180000, 0xFFFF1078),
    Step::Write(0x40180004, 0x11FF1146),
    Step::Write(0x40180008, 0x08000000),
    Step::Write(0x40180004, 0x40000000),
    Step::WaitPll,
    Step::Write(0x500100C4, 0x30400000),
    Step::Write(0x500100C4, 0xC0000000),
    Step::Write(0x40180014, 0xFFFF0000),
    Step::Write(0x40180018, 0x03000100),
    Step::Write(0x40180010, 0x00010001),
    Step::Write(0x50010040, 0xC0000000),
    Step::Write(0x50030004, 0x00034085),
    Step::Write(0x50030000, 0x00004000),
    Step::Write(0x50010048, 0x000C0000),
    Step::Write(0x50030004, 0x00034085),
    Step::Write(0x50030000, 0x00004000),
    Step::Write(0x50010048, 0x00030000),
    Step::Write(0x50030004, 0x00034085),
    Step::Write(0x50030000, 0x00004000),
    Step::Write(0x50010040, 0x30000000),
    Step::Write(0x50030004, 0x000340C5),
    Step::Write(0x50030000, 0x00004040),
    Step::Write(0x50010040, 0x0C000000),
    Step::Write(0x50030004, 0x000340C5),
    Step::Write(0x50010050, 0x00200000),
    Step::Write(0x50010040, 0xC0000000),
    Step::Write(0x50010004, 0x0C000000),
    Step::Write(0x40160004, 0x00000000),
    Step::Write(0x50010014, 0x00200020),
    Step::Write(0x50010004, 0x30001000),
    Step::Write(0x50010044, 0x00030000),
    Step::Write(0x50030004, 0x000340C5),
    Step::Write(0x50010054, 0x00010001),
    Step::Write(0x50010000, 0x00030001),
    Step::Write(0x50010000, 0x000C0004),
    Step::Write(0x50010000, 0x00300010),
    Step::Write(0x50010000, 0x00C00040),
    Step::Write(0x50010000, 0x03000100),
    Step::Write(0x50010000, 0x0C000400),
    Step::Write(0x50010000, 0x30001000),
    Step::Write(0x50010000, 0xC0004000),
    Step::Write(0x50010004, 0x00030001),
    Step::Write(0x50010004, 0x000C0004),
    Step::Write(0x50010004, 0x00300010),
    Step::Write(0x50010040, 0x03000000),
    Step::Write(0x50030004, 0x000340D5),
    Step::Write(0x50030000, 0x00004040),
    Step::Write(0x50010024, 0x00C00000),
    Step::Write(0x40170004, 0x00000000),
    Step::Write(0x50010034, 0x00080008),
    Step::Write(0x50010020, 0x0C000400),
    Step::Write(0x50010020, 0x30001000),
    Step::Write(0x50010020, 0xC0004000),
    Step::Write(0x50010024, 0x00030001),
    Step::Write(0x50010024, 0x000C0004),
    Step::Write(0x50010024, 0x00300010),
    Step::Write(0x500100C4, 0x00010000),
    Step::Write(0x50010044, 0x30000000),
    Step::Write(0x50010044, 0x30000000),
    Step::Write(0x50030004, 0x000300D5),
    Step::Write(0x50010020, 0x00030001),
    Step::Write(0x50010020, 0x000C0004),
    Step::Write(0x50010020, 0x00300010),
    Step::Write(0x50010020, 0x00C00040),
    Step::Write(0x50010044, 0xC0000000),
    Step::Write(0x50030004, 0x000380D5),
    Step::Write(0x50030000, 0x0000C040),
    Step::Write(0x50010054, 0x00800000),
    Step::Write(0x50010004, 0x00C00000),
    Step::Write(0x40160004, 0x00000000),
    Step::Write(0x50010014, 0x00080000),
    Step::Write(0x50010004, 0x03000000),
    Step::Write(0x40160004, 0x00000000),
    Step::Write(0x50010014, 0x00100000),
    Step::Write(0x50010044, 0x00300000),
    Step::Write(0x50010044, 0x00C00000),
    Step::Write(0x50030000, 0x0000C040),
    Step::Write(0x50030000, 0x0000C040),
    Step::Write(0x50010044, 0x000C0000),
    Step::Write(0x50030004, 0x000380D5),
    Step::Write(0x50010054, 0x00020000),
    Step::Write(0x50010004, 0x03000000),
    Step::Write(0x40160004, 0x00000000),
    Step::Write(0x50010014, 0x00100000),
    Step::Write(0x50010020, 0x03000000),
    Step::Write(0x40170004, 0x00000010),
    Step::Write(0x50010020, 0x03000000),
    Step::Write(0x40170004, 0x00000010),
    Step::Write(0x40170000, 0x00000000),
    Step::Write(0x50010040, 0x000C0000),
    Step::Write(0x50030004, 0x000380D7),
    Step::Write(0x50030000, 0x0000C042),
    Step::Write(0x50010040, 0x00300000),
    Step::Write(0x50030004, 0x000380D7),
    Step::Write(0x50030000, 0x0000C042),
    Step::Write(0x50010040, 0xC0000000),
    Step::Write(0x50030004, 0x000380D7),
    Step::Write(0x50030000, 0x0000C042),
    Step::Write(0x50010048, 0x000C0000),
    Step::Write(0x50030004, 0x000380D7),
    Step::Write(0x50030000, 0x0000C042),
    Step::Write(0x50010048, 0x00030000),
    Step::Write(0x50030004, 0x000380D7),
    Step::Write(0x50030000, 0x0000C042),
    Step::Write(0x50010044, 0x30000000),
    Step::Write(0x50030004, 0x0003C0D7),
    Step::Write(0x50030000, 0x0000C042),
    Step::Write(0x50010040, 0x00030000),
    Step::Write(0x50030004, 0x0003C0D7),
    Step::Write(0x50030000, 0x0000C042),
    Step::Write(0x500100BC, 0x0C000000),
    Step::Write(0x50010004, 0x30001000),
    Step::Write(0x50010004, 0x0C000400),
    Step::Write(0x401800C0, 0x02000200),
    Step::Write(0x401800C0, 0x02000000),
    Step::Write(0x40180084, 0x40000000),
    Step::Write(0x401800A0, 0x04000000),
    Step::Write(0x4018003C, 0x00800080),
    Step::Write(0x4018003C, 0x003F0000),
    Step::Write(0x40180084, 0x02000000),
    Step::Write(0x401800C4, 0x00020000),
    Step::Write(0x40180030, 0x9F009F00),
    Step::Write(0x50010000, 0xFFFF5555),
    Step::Write(0x50010004, 0x003F0015),
    Step::Write(0x50010024, 0x00C00040),
    Step::Write(0x40180084, 0x02000000),
    Step::Write(0x40180084, 0x02000200),
    Step::Write(0x40180084, 0x02000000),
    Step::Write(0x401800C4, 0x00020000),
    Step::Write(0x40180030, 0x009F009F),
    Step::Write(0x50010020, 0xFC005400),
    Step::Write(0x50010024, 0x003F0015),
    Step::Write(0x40180084, 0x01000000),
    Step::Write(0x40180084, 0x01000100),
    Step::Write(0x40180098, 0x10000000),
    Step::Write(0x40180098, 0x08000000),
    // Seconde série de l'origine, à 6,4 ms : un diviseur à 23 et l'horloge qu'il alimente
    // (bit 10), juste avant les premières lectures des touches. Sans doute le SARADC :
    // 24 MHz / 24 = 1 MHz. L'émulateur ignore les horloges, d'où l'oubli.
    Step::Write(0x4018002C, 0x00FF0017),
    Step::Write(0x500100CC, 0x000E0006),
    Step::Write(0x500100CC, 0x00700050),
    Step::Write(0x500100CC, 0x00010001),
    Step::Write(0x40180080, 0x04000000),
    Step::Write(0x401800A4, 0x00080000),
    // 18 ms.
    Step::Write(0x50010040, 0x0C000000),
    Step::Write(0x50010050, 0x00200000),
    // 820 ms, avant l'écran : un bloc sort de reset, rôle inconnu.
    Step::Write(0x401800C0, 0x20000000),
];

/// À appeler tout de suite après `power::hold`, avant tout autre périphérique.
pub fn init() {
    // Avant la séquence : jusqu'au premier tic d'horloge, rien d'autre ne le relance.
    crate::watchdog::feed();
    for step in SEQUENCE {
        match *step {
            Step::Write(address, value) if address == GPIO2_DATA || address == GPIO2_DIRECTION => {
                reg::write(address, value | POWER_HOLD);
            }
            Step::Write(address, value) => reg::write(address, value),
            Step::WaitPll => {
                for _ in 0..PLL_POLL_LIMIT {
                    if reg::read(PLL_CONTROL) & PLL_LOCKED != 0 {
                        break;
                    }
                }
            }
        }
    }
}
