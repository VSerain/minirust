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

/// État du tirage pseudo-aléatoire. Zéro : pas encore semé.
static RANDOM: AtomicU32 = AtomicU32::new(0);

pub fn random() -> u32 {
    let mut x = RANDOM.load(Ordering::Relaxed);
    if x == 0 {
        // Semé au premier tirage par l'horloge en µs : il arrive après un temps qui dépend de
        // l'utilisateur, donc la suite change d'un allumage à l'autre. Avec une graine fixe,
        // chaque allumage rejouait les mêmes titres dans le même ordre.
        x = minirust_sdk::clock::now_us().wrapping_mul(0x9E37_79B9) | 1;
    }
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
        Mode::Shuffle => Some(shuffle_step(index, count, true)),
        Mode::RepeatAll => Some((index + 1) % count),
        Mode::Sequential => (index + 1 < count).then_some(index + 1),
    }
}

/// Morceau suivant, demandé par une touche : même « répéter le titre » avance.
pub fn next(index: usize, count: usize, mode: Mode) -> usize {
    match mode {
        Mode::Shuffle => shuffle_step(index, count, true),
        _ => (index + 1) % count,
    }
}

/// Morceau précédent, demandé par une touche.
pub fn previous(index: usize, count: usize, mode: Mode) -> usize {
    match mode {
        Mode::Shuffle => shuffle_step(index, count, false),
        _ => (index + count - 1) % count,
    }
}

/// Ordre du mode aléatoire : une permutation de toute la file, tirée au hasard. On la
/// parcourt pas à pas, donc aucun titre ne revient avant que tous les autres soient passés ;
/// au bout, un nouvel ordre est tiré. Tirer chaque titre indépendamment ramenait souvent les
/// mêmes (et parfois le même deux fois de suite).
///
/// La permutation n'est pas rangée en mémoire (la file va jusqu'à 4096 titres) : c'est un
/// petit chiffrement de Feistel sur 2^k valeurs, réappliqué tant que le résultat dépasse la
/// file (« cycle walking »). Il se défait aussi : du titre en cours, on retrouve sa place.
struct Order {
    key: u32,
    count: usize,
    /// Place, dans la permutation, du titre qui ouvre le tour.
    start: usize,
    /// Dernier titre rendu. Un autre titre en cours (file changée, titre choisi à la main) :
    /// un nouveau tour part de lui.
    last: usize,
}

static mut ORDER: Order = Order { key: 0, count: 0, start: 0, last: usize::MAX };

const ROUNDS: u32 = 4;

/// Bits de chaque moitié : 2^(2·half) ≥ count.
fn half_bits(count: usize) -> u32 {
    let bits = usize::BITS - (count.max(2) - 1).leading_zeros();
    bits.div_ceil(2).max(1)
}

fn round(value: u32, key: u32, round: u32) -> u32 {
    let mut x = value ^ key.rotate_left(round * 8) ^ round.wrapping_mul(0x85EB_CA6B);
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x297A_2D39);
    x ^ x >> 13
}

fn feistel(value: u32, key: u32, half: u32, forward: bool) -> u32 {
    let mask = (1u32 << half) - 1;
    let (mut left, mut right) = (value >> half, value & mask);
    if forward {
        for r in 0..ROUNDS {
            (left, right) = (right, left ^ (round(right, key, r) & mask));
        }
    } else {
        for r in (0..ROUNDS).rev() {
            (left, right) = (right ^ (round(left, key, r) & mask), left);
        }
    }
    left << half | right
}

/// Place `position` → titre (`forward`), ou titre → place.
fn permute(value: usize, order: &Order, forward: bool) -> usize {
    let half = half_bits(order.count);
    let mut x = value as u32;
    loop {
        x = feistel(x, order.key, half, forward);
        if (x as usize) < order.count {
            return x as usize;
        }
    }
}

/// Titre après (ou avant) `index` dans l'ordre aléatoire.
fn shuffle_step(index: usize, count: usize, forward: bool) -> usize {
    if count <= 1 {
        return 0;
    }
    let order = unsafe { &mut *core::ptr::addr_of_mut!(ORDER) };
    let index = index.min(count - 1);
    if order.count != count || order.key == 0 || order.last != index {
        new_tour(order, count, index);
    }
    // Rang du titre en cours dans le tour (0 : celui qui l'a ouvert).
    let rank = (permute(index, order, false) + count - order.start) % count;
    let next = if forward { rank + 1 } else { rank + count - 1 };
    let chosen = if forward && next == count {
        // Tour complet : un autre ordre, qui ne recommence pas par le titre qui vient de finir.
        let mut first = index;
        for _ in 0..8 {
            new_tour(order, count, random() as usize % count);
            first = permute(order.start, order, true);
            if first != index {
                break;
            }
        }
        first
    } else {
        permute((order.start + next % count) % count, order, true)
    };
    order.last = chosen;
    chosen
}

/// Nouvel ordre, dont le tour s'ouvre sur `first`.
fn new_tour(order: &mut Order, count: usize, first: usize) {
    (order.key, order.count) = (random() | 1, count);
    order.start = permute(first, order, false);
}
