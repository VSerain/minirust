//! Boutons du lecteur.
//!
//! Cinq boutons partagent un seul fil : chacun passe par une résistance
//! différente, donc l'ADC lit une valeur différente selon le bouton enfoncé.
//! Le bouton marche/arrêt, lui, a sa propre broche.
use crate::{adc, clock, gpio::Pin};
use core::sync::atomic::{AtomicU16, AtomicU32, AtomicU8, Ordering};

const POWER_KEY: Pin = Pin::new(2, 5);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Power,
    Minus,
    Plus,
    Play,
    Menu,
    Back,
}

/// Traduit une lecture ADC en bouton, avec les seuils du firmware d'origine.
pub fn decode(reading: u16) -> Option<Key> {
    match reading {
        0..=69 => Some(Key::Plus),
        70..=183 => Some(Key::Minus),
        200..=319 => Some(Key::Play),
        320..=409 => Some(Key::Menu),
        450..=549 => Some(Key::Back),
        _ => None,
    }
}

const KEYS: [Key; 6] = [Key::Power, Key::Minus, Key::Plus, Key::Play, Key::Menu, Key::Back];
/// Touche tenue à distance (port série de diagnostic) : rang dans `KEYS` plus un, 0 si
/// aucune, et l'heure où elle se relâche.
static VIRTUAL: AtomicU8 = AtomicU8::new(0);
static VIRTUAL_UNTIL: AtomicU32 = AtomicU32::new(0);

/// Fait comme si `key` était tenue pendant `ms`. Les vrais boutons passent avant.
pub fn hold(key: Key, ms: u32) {
    let rank = KEYS.iter().position(|k| *k == key).unwrap_or(0) as u8 + 1;
    VIRTUAL_UNTIL.store(clock::now_ms().wrapping_add(ms), Ordering::Relaxed);
    VIRTUAL.store(rank, Ordering::Relaxed);
}

fn held_virtually() -> Option<Key> {
    let rank = VIRTUAL.load(Ordering::Relaxed);
    if rank == 0 {
        return None;
    }
    if clock::now_ms().wrapping_sub(VIRTUAL_UNTIL.load(Ordering::Relaxed)) as i32 >= 0 {
        VIRTUAL.store(0, Ordering::Relaxed);
        return None;
    }
    KEYS.get(rank as usize - 1).copied()
}

/// Dernière lecture brute de l'échelle des boutons, pour le diagnostic.
static LAST_READING: AtomicU16 = AtomicU16::new(0);

/// La lecture brute derrière le dernier `pressed`.
pub fn last_reading() -> u16 {
    LAST_READING.load(Ordering::Relaxed)
}

/// Le bouton enfoncé en ce moment, s'il y en a un.
pub fn pressed() -> Option<Key> {
    if POWER_KEY.is_high() {
        return Some(Key::Power);
    }
    let reading = adc::read(adc::CHANNEL_KEYS);
    LAST_READING.store(reading, Ordering::Relaxed);
    decode(reading).or_else(held_virtually)
}

/// Détecte les appuis : signale chaque appui une seule fois, même s'il dure.
/// Pour les appuis longs et doubles, voir `ui::gestures` dans le firmware.
#[derive(Default)]
pub struct Scanner {
    held: Option<Key>,
}

impl Scanner {
    pub const fn new() -> Scanner {
        Scanner { held: None }
    }

    pub fn poll(&mut self) -> Option<Key> {
        let now = pressed();
        let fresh = if now != self.held { now } else { None };
        self.held = now;
        fresh
    }
}
