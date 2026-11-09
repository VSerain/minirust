//! Boutons du lecteur.
//!
//! Cinq boutons partagent un seul fil : chacun passe par une résistance
//! différente, donc l'ADC lit une valeur différente selon le bouton enfoncé.
//! Le bouton marche/arrêt, lui, a sa propre broche.
use crate::{adc, gpio::Pin};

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

/// Le bouton enfoncé en ce moment, s'il y en a un.
pub fn pressed() -> Option<Key> {
    if POWER_KEY.is_high() {
        return Some(Key::Power);
    }
    decode(adc::read(adc::CHANNEL_KEYS))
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
