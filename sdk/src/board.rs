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
/// Attente du verrouillage de la PLL : une microseconde par essai, comme l'origine.
const PLL_LOCK_TRIES: u32 = 240_000;
/// Lectures « verrouillée » de suite exigées avant de basculer.
const PLL_LOCK_STEADY: u32 = 8;
/// Sélection de l'horloge du cœur : bit 0 à 1, la PLL ; à 0, le quartz.
const CLOCK_SOURCE: u32 = 0x4018_0010;
const CLOCK_DIVIDERS: u32 = 0x4018_0014;
const CLOCK_MUX: u32 = 0x4018_0018;
const PLL_FEEDBACK: u32 = 0x4018_0000;
const PLL_EXTRA: u32 = 0x4018_0008;
const GRF_MEMORY_TIMING: u32 = 0x5001_00C4;
/// Ce que l'origine écrit pour revenir au quartz (relevé à `0x030522D2` dans MINIV400).
const LEAVE_PLL: [(u32, u32); 3] = [(CLOCK_SOURCE, 0x0001_0000), (CLOCK_DIVIDERS, 0xFFFF_0000), (CLOCK_MUX, 0x0300_0000)];

enum Step {
    Write(u32, u32),
    /// Attend que la PLL soit verrouillée.
    WaitPll,
    /// Si le cœur tourne sur la PLL, le ramène sur le quartz de 24 MHz avant d'y toucher.
    LeavePll,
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
    // L'origine teste d'abord la source du cœur : le chargeur le laisse sur la PLL, qu'on
    // ne peut pas éteindre sous ses pieds. L'émulateur partait du quartz, d'où l'oubli : le
    // vrai lecteur se figeait ici.
    Step::LeavePll,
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

/// Repères de `init_marked` : après combien de pas de `SEQUENCE`, et quel numéro.
/// 0 pas : juste après la nourriture du chien de garde. Puis broches et GRF (24 pas), resets
/// (28), portes d'horloge (37), retour au quartz, réglage de la PLL et son attente (46), la
/// moitié du reste, la fin.
const MARKS: &[(usize, u32)] = &[(0, 2), (24, 3), (28, 4), (37, 5), (46, 6), (121, 7), (usize::MAX, 8)];
/// Pas de `SEQUENCE` après lequel la PLL est verrouillée : le cœur ne tourne plus à 24 MHz.
const PLL_DONE: usize = 46;

/// À appeler tout de suite après `power::hold`, avant tout autre périphérique.
pub fn init() {
    init_marked(|_, _| {});
}

/// `init`, en appelant `mark(numéro, MHz du cœur)` aux points de `MARKS` : pour savoir, sur un
/// vrai lecteur sans écran, jusqu'où la mise en route est allée (`diag`, fonction `etapes`).
pub fn init_marked(mark: impl Fn(u32, u32)) {
    // Avant la séquence : jusqu'au premier tic d'horloge, rien d'autre ne le relance.
    crate::watchdog::feed();
    let mhz = |done: usize| if done >= PLL_DONE { crate::clock::core_hz() / 1_000_000 } else { 24 };
    let mark_after = |done: usize| {
        for &(after, number) in MARKS {
            if after == done || (after == usize::MAX && done == SEQUENCE.len()) {
                mark(number, mhz(done));
            }
        }
    };
    mark_after(0);
    for (index, step) in SEQUENCE.iter().enumerate() {
        match *step {
            Step::Write(address, value) if address == GPIO2_DATA || address == GPIO2_DIRECTION => {
                reg::write(address, value | POWER_HOLD);
            }
            Step::Write(address, value) => reg::write(address, value),
            Step::LeavePll => {
                if reg::read(CLOCK_SOURCE) & 1 != 0 {
                    for (address, value) in LEAVE_PLL {
                        reg::write(address, value);
                    }
                }
            }
            Step::WaitPll => {
                for _ in 0..PLL_POLL_LIMIT {
                    if reg::read(PLL_CONTROL) & PLL_LOCKED != 0 {
                        break;
                    }
                }
            }
        }
        mark_after(index + 1);
    }
}

/// Réglage complet de l'horloge du cœur, tel que l'origine le pose : PLL, temporisation
/// mémoire (GRF `0xC4`), diviseurs et sélection d'horloge.
pub struct CoreClock {
    pub hz: u32,
    pll: (u32, u32),
    memory: (u32, u32),
    dividers: u32,
    bus: u32,
    /// Temporisation du bus de l'écran (`VOP_MCU_TIMING`). Comptée en cycles : gardée à
    /// `0x1041` à 232 MHz, les impulsions d'écriture devenaient trop courtes pour la dalle,
    /// qui perdait des octets (fenêtres et format faux : image en double, teinte bleue).
    pub(crate) screen_timing: u32,
}

/// 96 MHz : notre réglage de démarrage, et celui de l'origine hors lecture.
pub const CLOCK_96_MHZ: CoreClock =
    CoreClock { hz: 96_000_000, pll: (0xFFFF_1078, 0x11FF_1146), memory: (0x3040_0000, 0xC000_0000), dividers: 0xFFFF_0000, bus: 0x0300_0100, screen_timing: 0x1041 };
/// 232 MHz : celui de l'origine pendant la lecture d'un MP3 (relevé sur MINIV400). La PLL
/// sort 1392 MHz, divisés par 6 pour le cœur (`0x14` bits 0 à 3) ; la mémoire passe en
/// temporisation lente (les deux groupes de bits de `0xC4`).
pub const CLOCK_232_MHZ: CoreClock =
    CoreClock { hz: 232_000_000, pll: (0xFFFF_115C, 0x11FF_1046), memory: (0x3040_3040, 0xC000_C000), dividers: 0xFFFF_3005, bus: 0x0300_0200, screen_timing: 0x3083 };

/// Change l'horloge du cœur, dans l'ordre de la routine de l'origine (`0x030522C4`) :
/// retour au quartz, temporisation de l'écran, PLL arrêtée et reprogrammée, mémoire réglée,
/// attente du verrouillage, puis diviseurs et retour sur la PLL. Les interruptions sont coupées pendant ce temps.
/// Le temps (`clock`) et les pilotes qui en dépendent sont à recaler ensuite.
pub fn set_core_clock(clock: &CoreClock) {
    crate::interrupts::critical(|| {
        for (address, value) in LEAVE_PLL {
            reg::write(address, value);
        }
        // Sur le quartz, l'écran tient avec l'une ou l'autre : l'origine la change ici.
        reg::write(crate::display::TIMING, clock.screen_timing);
        reg::write(PLL_CONTROL, 0x8000_8000);
        reg::write(PLL_CONTROL, 0x4000_4000);
        reg::write(PLL_EXTRA, 0x0800_0000);
        reg::write(PLL_FEEDBACK, clock.pll.0);
        reg::write(PLL_CONTROL, clock.pll.1);
        reg::write(PLL_EXTRA, 0x0800_0000);
        reg::write(PLL_CONTROL, 0x4000_0000);
        reg::write(GRF_MEMORY_TIMING, clock.memory.0);
        reg::write(GRF_MEMORY_TIMING, clock.memory.1);
        wait_for_pll_lock();
        // Une microseconde entre chaque étape, comme l'origine : enchaînées, la bascule
        // pouvait se faire avant que les diviseurs aient pris.
        reg::write(CLOCK_DIVIDERS, clock.dividers);
        crate::clock::delay_us(1);
        reg::write(CLOCK_MUX, clock.bus);
        crate::clock::delay_us(1);
        reg::write(CLOCK_SOURCE, 0x0001_0001);
    });
}

/// Attend que la PLL soit verrouillée, comme l'origine (`0x030523A2`) : une microseconde avant
/// chaque lecture du bit, au plus ~240 ms. Lu aussitôt la PLL rallumée, ce bit pouvait encore
/// dire « verrouillée » : on basculait sur une PLL instable, et le cœur restait bien plus lent
/// que prévu (vrai lecteur, au lancement d'un morceau : son haché, temps qui avançait dix fois
/// trop lentement, USB figé). On exige en plus plusieurs lectures de suite.
fn wait_for_pll_lock() {
    let mut steady = 0;
    for _ in 0..PLL_LOCK_TRIES {
        crate::clock::delay_us(1);
        steady = if reg::read(PLL_CONTROL) & PLL_LOCKED != 0 { steady + 1 } else { 0 };
        if steady >= PLL_LOCK_STEADY {
            return;
        }
    }
}
