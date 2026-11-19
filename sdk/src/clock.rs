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

/// Un pilote à prévenir avant et après chaque changement d'horloge (l'USB, quand il tourne).
/// Inscrit par le pilote lui-même : sans lui, rien n'est lié dans l'image.
static mut CHANGE_HOOKS: Option<(fn(), fn())> = None;

/// Inscrit le pilote à prévenir autour des changements d'horloge.
pub(crate) fn on_change(before: fn(), after: fn()) {
    unsafe { core::ptr::addr_of_mut!(CHANGE_HOOKS).write_volatile(Some((before, after))) };
}

/// Passe le cœur à l'horloge `clock`, et recale d'un coup tout ce qui en dépend : le temps
/// (SysTick garde sa période de 10 ms), la temporisation de l'écran (dans `board`), les
/// horloges du stockage et le diviseur d'I2C0 ; l'USB est mis en attente pendant le changement. Le seul endroit où la vitesse change : recaler
/// chaque pilote à part en oubliait (la carte microSD restait 14 fois trop lente à 96 MHz).
pub fn set_core_clock(clock: &crate::board::CoreClock) {
    if core_hz() == clock.hz {
        return;
    }
    let hooks = unsafe { core::ptr::addr_of!(CHANGE_HOOKS).read_volatile() };
    if let Some((before, _)) = hooks {
        before();
    }
    crate::board::set_core_clock(clock);
    if let Some((_, after)) = hooks {
        after();
    }
    unsafe { core::ptr::write_volatile(core::ptr::addr_of_mut!(CORE_HZ), clock.hz) };
    reg::write(SYST_RVR, period() - 1);
    reg::write(SYST_CVR, 0);
    crate::mmc::follow_core_clock();
    crate::i2c::follow_core_clock();
}

/// Démarre le compteur. À appeler une fois au démarrage, après `interrupts::start`.
pub fn start() {
    reg::write(SYST_RVR, period() - 1);
    reg::write(SYST_CVR, 0);
    reg::write(SYST_CSR, ENABLE_WITH_INTERRUPT);
}

// Entrée de SysTick : retrouve la pile où le processeur a rangé les registres de ce qu'il
// interrompt, pour que `echo_on_tick` sache où en était le code (voir `watch_ticks`).
core::arch::global_asm!(
    ".section .text.echo_tick,\"ax\",%progbits",
    ".global echo_tick_entry",
    ".thumb_func",
    "echo_tick_entry:",
    "tst lr, #4",
    "ite eq",
    "mrseq r0, msp",
    "mrsne r0, psp",
    "b echo_on_tick",
);

extern "C" {
    pub(crate) fn echo_tick_entry();
}

/// Appelée à chaque tick avec l'adresse interrompue (PC) et LR, si inscrite.
static mut TICK_WATCH: Option<fn(u32, u32)> = None;

/// Inscrit une fonction appelée sous interruption à chaque tick (10 ms) avec le PC et le LR
/// du code interrompu : de quoi dire où une boucle principale figée est coincée.
pub fn watch_ticks(watch: fn(u32, u32)) {
    unsafe { core::ptr::addr_of_mut!(TICK_WATCH).write_volatile(Some(watch)) };
}

#[no_mangle]
unsafe extern "C" fn echo_on_tick(frame: *const u32) {
    TICKS.fetch_add(1, Ordering::Relaxed);
    crate::watchdog::feed();
    if let Some(watch) = core::ptr::addr_of!(TICK_WATCH).read_volatile() {
        // Pile d'exception : r0 r1 r2 r3 r12 lr pc xpsr.
        watch(frame.add(6).read_volatile(), frame.add(5).read_volatile());
    }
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
