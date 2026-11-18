//! Où passe le temps de la boucle principale (version `etapes` seulement).
//!
//! Chaque partie mesurée additionne ses microsecondes ; toutes les deux secondes, une ligne
//! `BOUCLE` les donne en millisecondes, avec le nombre de tours (appels de `Player::tick`), le
//! plus long écart entre deux tours, et les lectures du stockage. Sans la version `etapes`,
//! `begin` rend 0 et rien n'est compté.
use crate::engine::trace;
use core::sync::atomic::{AtomicU32, Ordering};
use echo_sdk::clock;

#[derive(Clone, Copy)]
pub enum Part {
    /// `Player::tick` hors pochette : servir le son.
    Pump,
    /// Pas de décodage de la pochette.
    Cover,
    /// Tout ce qui se passe entre deux `Player::tick`.
    Outside,
    /// Textes qui défilent sur l'écran de lecture.
    Texts,
    /// Temps écoulé et paroles.
    Position,
    /// Lecture des boutons.
    Keys,
    Battery,
    Bluetooth,
    /// Lectures du stockage (carte ou mémoire interne), et leur nombre.
    Storage,
}

const PARTS: usize = 9;
const REPORT_MS: u32 = 2000;
const US_PER_MS: u32 = 1000;

#[allow(clippy::declare_interior_mutable_const)]
const ZERO: AtomicU32 = AtomicU32::new(0);
static SUMS: [AtomicU32; PARTS] = [ZERO; PARTS];
static STORAGE_READS: AtomicU32 = AtomicU32::new(0);
static TICKS: AtomicU32 = AtomicU32::new(0);
static LONGEST_US: AtomicU32 = AtomicU32::new(0);
static LAST_TICK_END: AtomicU32 = AtomicU32::new(0);
/// Temps de pochette du `Player::tick` en cours, à retirer du temps passé sur le son.
static TICK_COVER_US: AtomicU32 = AtomicU32::new(0);
static REPORT_AT: AtomicU32 = AtomicU32::new(0);

/// Début d'une mesure, à rendre à `end`.
#[inline]
pub fn begin() -> u32 {
    // Constant hors `etapes` : tout le reste disparaît alors à la compilation.
    if cfg!(feature = "etapes") && trace::enabled() { clock::now_us() } else { 0 }
}

/// Fin d'une mesure commencée par `begin`.
#[inline]
pub fn end(part: Part, started: u32) {
    if started == 0 {
        return;
    }
    let spent = clock::now_us().wrapping_sub(started);
    SUMS[part as usize].fetch_add(spent, Ordering::Relaxed);
    match part {
        Part::Storage => {
            STORAGE_READS.fetch_add(1, Ordering::Relaxed);
        }
        Part::Cover => {
            TICK_COVER_US.fetch_add(spent, Ordering::Relaxed);
        }
        _ => {}
    }
}

/// Début d'un `Player::tick` : le temps depuis la fin du précédent compte « hors du son ».
pub fn tick_begins() -> u32 {
    let now = begin();
    if now == 0 {
        return 0;
    }
    let last = LAST_TICK_END.load(Ordering::Relaxed);
    if last != 0 {
        let gap = now.wrapping_sub(last);
        SUMS[Part::Outside as usize].fetch_add(gap, Ordering::Relaxed);
        LONGEST_US.fetch_max(gap, Ordering::Relaxed);
    }
    TICKS.fetch_add(1, Ordering::Relaxed);
    now
}

/// Fin d'un `Player::tick` : son temps, moins celui de la pochette, compte pour le son.
pub fn tick_ends(started: u32) {
    if started == 0 {
        return;
    }
    let now = clock::now_us();
    let cover = TICK_COVER_US.swap(0, Ordering::Relaxed);
    SUMS[Part::Pump as usize].fetch_add(now.wrapping_sub(started).saturating_sub(cover), Ordering::Relaxed);
    LAST_TICK_END.store(now, Ordering::Relaxed);
    report();
}

fn report() {
    let now = clock::now_ms();
    if now.wrapping_sub(REPORT_AT.load(Ordering::Relaxed)) < REPORT_MS {
        return;
    }
    REPORT_AT.store(now, Ordering::Relaxed);
    let ms = |part: Part| SUMS[part as usize].swap(0, Ordering::Relaxed) / US_PER_MS;
    let values = [
        TICKS.swap(0, Ordering::Relaxed),
        LONGEST_US.swap(0, Ordering::Relaxed) / US_PER_MS,
        ms(Part::Pump),
        ms(Part::Cover),
        ms(Part::Outside),
        ms(Part::Texts),
        ms(Part::Position),
        ms(Part::Keys),
        ms(Part::Battery),
        ms(Part::Bluetooth),
        ms(Part::Storage),
        STORAGE_READS.swap(0, Ordering::Relaxed),
    ];
    trace::status("BOUCLE TOURS MAX SON POCH HORS TXT POS TOUCH BATT BT SD NSD", &values);
}
