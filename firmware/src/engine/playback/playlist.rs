//! Choix du morceau suivant dans la file, selon le mode de lecture.
use crate::engine::storage::settings::{Choice, Settings};
use core::sync::atomic::{AtomicU32, Ordering};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    RepeatAll,
    RepeatOne,
    Sequential,
    Shuffle,
}

/// État du tirage pseudo-aléatoire.
static RANDOM: AtomicU32 = AtomicU32::new(0x9E37_79B9);

pub fn random() -> u32 {
    let mut x = RANDOM.load(Ordering::Relaxed);
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    RANDOM.store(x, Ordering::Relaxed);
    x
}

pub fn mode(settings: &Settings) -> Mode {
    match settings.get(Choice::Repeat) {
        0 => Mode::RepeatAll,
        1 => Mode::RepeatOne,
        3 => Mode::Shuffle,
        _ => Mode::Sequential,
    }
}

/// Morceau à enchaîner quand le précédent est allé au bout. `None` : on s'arrête.
pub fn after_track(index: usize, count: usize, mode: Mode) -> Option<usize> {
    match mode {
        Mode::RepeatOne => Some(index),
        Mode::Shuffle => Some(random() as usize % count),
        Mode::RepeatAll => Some((index + 1) % count),
        Mode::Sequential => (index + 1 < count).then_some(index + 1),
    }
}

/// Morceau suivant, demandé par une touche : même « répéter le titre » avance.
pub fn next(index: usize, count: usize, mode: Mode) -> usize {
    match mode {
        Mode::Shuffle => random() as usize % count,
        _ => (index + 1) % count,
    }
}

/// Morceau précédent, demandé par une touche.
pub fn previous(index: usize, count: usize, mode: Mode) -> usize {
    match mode {
        Mode::Shuffle => random() as usize % count,
        _ => (index + count - 1) % count,
    }
}
