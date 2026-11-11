//! Santé de la lecture : dit si le lecteur manque de puissance, avant que ça ne s'entende.
//!
//! - Coupures : l'anneau s'est vidé en pleine lecture, le son s'est arrêté le temps que le
//!   décodeur rattrape. Une seule s'entend.
//! - Réserve minimale : le moins de son d'avance qu'a eu l'anneau en pleine lecture. Elle
//!   baisse bien avant la première coupure : sous quelques dizaines de millisecondes, la
//!   marge est faible.
//!
//! Fin de morceau, pause et saut vident l'anneau normalement : ils ne comptent pas.
//! Valeurs cumulées depuis l'allumage.
use core::sync::atomic::{AtomicU32, Ordering};

static UNDERRUNS: AtomicU32 = AtomicU32::new(0);
static MIN_RESERVE_MS: AtomicU32 = AtomicU32::new(u32::MAX);

pub fn note_underrun() {
    UNDERRUNS.fetch_add(1, Ordering::Relaxed);
}

pub fn note_reserve(ms: u32) {
    MIN_RESERVE_MS.fetch_min(ms, Ordering::Relaxed);
}

pub fn underruns() -> u32 {
    UNDERRUNS.load(Ordering::Relaxed)
}

/// `None` tant que rien n'a été joué.
pub fn min_reserve_ms() -> Option<u32> {
    let ms = MIN_RESERVE_MS.load(Ordering::Relaxed);
    (ms != u32::MAX).then_some(ms)
}
