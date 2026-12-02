//! Transforme l'état des boutons en gestes : clic, double clic, appui long.
//!
//! Durées relevées sur le firmware d'origine. Plus et moins attendent un éventuel second
//! appui avant de valoir un clic ; les autres touches répondent au relâchement.
use minirust_sdk::clock;
use minirust_sdk::keys::{self, Key};

/// À partir de cette durée, un appui est long.
const LONG_MS: u32 = 500;
/// Temps accordé pour le second appui d'un double clic.
const DOUBLE_MS: u32 = 400;
/// Pendant un appui long, un `Repeat` à cette cadence.
const REPEAT_MS: u32 = 100;
/// Les boutons ne sont lus qu'à cette cadence : la lecture de l'ADC prend du temps, et la
/// boucle des écrans doit tourner vite pour servir le décodeur.
const SCAN_MS: u32 = 5;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    /// La touche vient de descendre.
    Down(Key),
    Click(Key),
    /// Plus ou moins relâché avant l'appui long. Il vient tout de suite, et le `Click` ou
    /// le `DoubleClick` suivra, une fois le second appui attendu.
    Tap(Key),
    DoubleClick(Key),
    /// L'appui dure : c'est un appui long.
    Long(Key),
    Repeat(Key),
    /// Fin d'un appui long.
    LongEnd(Key),
}

fn waits_for_double(key: Key) -> bool {
    matches!(key, Key::Plus | Key::Minus)
}

#[derive(Default)]
pub struct Gestures {
    held: Option<Key>,
    last_scan: u32,
    since: u32,
    long: bool,
    last_repeat: u32,
    /// Clic en attente d'un éventuel second appui, et l'heure de son relâchement.
    pending: Option<(Key, u32)>,
    /// Lecture différente de `held`, vue une fois : elle ne compte qu'à la lecture suivante.
    candidate: Option<Option<Key>>,
}

impl Gestures {
    pub fn new() -> Gestures {
        Gestures::default()
    }

    /// Ignore la touche déjà enfoncée, par exemple celle qui a allumé le lecteur.
    pub fn absorb(&mut self) {
        // Un clic de plus ou moins en attente appartenait à l'écran d'avant : lancé depuis une
        // liste juste après un plus, un morceau ouvrait sinon le volume en arrivant.
        self.pending = None;
        self.held = keys::pressed();
        self.long = true;
        self.last_repeat = u32::MAX;
    }

    fn released(&mut self, key: Key, now: u32) -> Option<Gesture> {
        if self.long {
            return Some(Gesture::LongEnd(key));
        }
        if !waits_for_double(key) {
            return Some(Gesture::Click(key));
        }
        if matches!(self.pending, Some((pending, _)) if pending == key) {
            self.pending = None;
            return Some(Gesture::DoubleClick(key));
        }
        self.pending = Some((key, now));
        Some(Gesture::Tap(key))
    }

    pub fn poll(&mut self) -> Option<Gesture> {
        let now = clock::now_ms();
        if now.wrapping_sub(self.last_scan) < SCAN_MS {
            return None;
        }
        self.last_scan = now;
        let key = keys::pressed();
        // Les cinq boutons partagent un fil : à l'appui et au relâchement, la tension passe
        // un instant par les valeurs des autres. Sur le vrai lecteur, une lecture tombée à ce
        // moment faisait un clic fantôme sur un autre bouton. Un changement ne compte donc
        // que s'il est lu deux fois de suite.
        if key != self.held && self.candidate != Some(key) {
            self.candidate = Some(key);
            return None;
        }
        self.candidate = None;
        // Un autre bouton pendant l'attente d'un double clic : c'était un clic simple, il passe
        // d'abord, et le nouvel appui au tour suivant.
        if let (Some((waiting, _)), Some(new)) = (self.pending, key) {
            if new != waiting && key != self.held {
                self.pending = None;
                self.candidate = Some(key);
                return Some(Gesture::Click(waiting));
            }
        }
        if key != self.held {
            // Version `etapes` : 0 aucun, 1 marche, 2 moins, 3 plus, 4 play, 5 menu, 6 retour.
            let code = |k: Option<Key>| k.map_or(0, |k| k as u32 + 1);
            crate::engine::trace::status("BOUTON AVANT APRES ADC", &[code(self.held), code(key), keys::last_reading() as u32]);
            let gesture = self.held.and_then(|previous| self.released(previous, now));
            self.held = key;
            self.since = now;
            self.long = false;
            return gesture.or(key.map(Gesture::Down));
        }
        if let Some(held) = self.held {
            let duration = now.wrapping_sub(self.since);
            if !self.long && duration >= LONG_MS {
                self.long = true;
                self.pending = None;
                self.last_repeat = now;
                return Some(Gesture::Long(held));
            }
            if self.long && self.last_repeat != u32::MAX && now.wrapping_sub(self.last_repeat) >= REPEAT_MS {
                self.last_repeat = now;
                return Some(Gesture::Repeat(held));
            }
            return None;
        }
        if let Some((key, at)) = self.pending {
            if now.wrapping_sub(at) >= DOUBLE_MS {
                self.pending = None;
                return Some(Gesture::Click(key));
            }
        }
        None
    }
}
