//! Base de temps, à partir du compteur SysTick du Cortex-M3.
//!
//! SysTick décompte à la fréquence du cœur et lève une interruption toutes les 10 ms, comme
//! sur le firmware d'origine. Elle compte le temps, et réveille le processeur quand il dort.
//! La boot ROM laisse les cœurs à 24 MHz : c'est au firmware de monter plus haut.
use crate::reg;
use core::sync::atomic::{AtomicU32, Ordering};

/// Lectures identiques du compteur au-delà desquelles on le considère arrêté.
const FROZEN_LIMIT: u32 = 100_000;
const SYST_CSR: u32 = 0xE000_E010;
const SYST_RVR: u32 = 0xE000_E014;
const SYST_CVR: u32 = 0xE000_E018;
const ENABLE_WITH_INTERRUPT: u32 = 0b111;
const TICKS_PER_SECOND: u32 = 100;
const MS_PER_TICK: u32 = 1000 / TICKS_PER_SECOND;

/// Fréquence du cœur supposée par les délais, en Hz. À mettre à jour si on change d'horloge.
/// L'émulateur la déduit de la période de SysTick.
pub static mut CORE_HZ: u32 = 96_000_000;

/// Périodes de SysTick depuis `start`.
static TICKS: AtomicU32 = AtomicU32::new(0);
/// Dernier résultat de `now_ms`, pour que le temps ne recule jamais.
static LAST_MS: AtomicU32 = AtomicU32::new(0);

/// Fréquence du cœur, telle que réglée par `board::init`.
pub fn core_hz() -> u32 {
    unsafe { core::ptr::read_volatile(core::ptr::addr_of!(CORE_HZ)) }
}

fn period() -> u32 {
    core_hz() / TICKS_PER_SECOND
}

/// Passe le cœur à l'horloge `clock` et recale le temps : SysTick garde sa période de 10 ms.
/// Les pilotes qui dépendent de la fréquence (stockage, I2C) sont à recaler par l'appelant.
pub fn set_core_clock(clock: &crate::board::CoreClock) {
    if core_hz() == clock.hz {
        return;
    }
    crate::board::set_core_clock(clock);
    unsafe { core::ptr::write_volatile(core::ptr::addr_of_mut!(CORE_HZ), clock.hz) };
    reg::write(SYST_RVR, period() - 1);
    reg::write(SYST_CVR, 0);
}

/// Démarre le compteur. À appeler une fois au démarrage, après `interrupts::start`.
pub fn start() {
    reg::write(SYST_RVR, period() - 1);
    reg::write(SYST_CVR, 0);
    reg::write(SYST_CSR, ENABLE_WITH_INTERRUPT);
}

/// Interruption SysTick.
pub(crate) unsafe extern "C" fn on_tick() {
    TICKS.fetch_add(1, Ordering::Relaxed);
    crate::watchdog::feed();
}

/// Attend au moins `us` microsecondes, en bouclant (le CPU reste occupé).
pub fn delay_us(us: u32) {
    let per_us = core_hz() / 1_000_000;
    let period = period();
    let mut left = us.saturating_mul(per_us);
    let mut last = reg::read(SYST_CVR);
    let mut frozen = 0;
    while left != 0 {
        let now = reg::read(SYST_CVR);
        // Un compteur arrêté (SysTick pas encore lancé, ou pas d'horloge) ferait boucler
        // pour toujours : on rend la main, l'attente aura été trop courte.
        frozen = if now == last { frozen + 1 } else { 0 };
        if frozen > FROZEN_LIMIT {
            return;
        }
        // Le compteur décompte, et repart de la période quand il arrive à zéro.
        let passed = if now <= last { last - now } else { last + period - now };
        last = now;
        left = left.saturating_sub(passed);
    }
}

/// Millisecondes depuis `start`.
pub fn now_ms() -> u32 {
    let period = period();
    let (ticks, count) = loop {
        let ticks = TICKS.load(Ordering::Relaxed);
        let count = reg::read(SYST_CVR);
        if TICKS.load(Ordering::Relaxed) == ticks {
            break (ticks, count);
        }
    };
    let ms = ticks * MS_PER_TICK + (period - 1 - count) / (core_hz() / 1000);
    // Sous interruptions masquées, le compteur peut repartir avant que `TICKS` ne bouge.
    let now = ms.max(LAST_MS.load(Ordering::Relaxed));
    LAST_MS.store(now, Ordering::Relaxed);
    now
}

/// Microsecondes depuis `start`, pour mesurer des durées courtes. Repart de zéro toutes les
/// 71 minutes environ : ne comparer que des instants proches, par `wrapping_sub`.
pub fn now_us() -> u32 {
    let period = period();
    let (ticks, count) = loop {
        let ticks = TICKS.load(Ordering::Relaxed);
        let count = reg::read(SYST_CVR);
        if TICKS.load(Ordering::Relaxed) == ticks {
            break (ticks, count);
        }
    };
    let per_us = (core_hz() / 1_000_000).max(1);
    ticks.wrapping_mul(MS_PER_TICK * 1000).wrapping_add((period - 1 - count.min(period - 1)) / per_us)
}

pub fn delay_ms(ms: u32) {
    delay_us(ms.saturating_mul(1000));
}
