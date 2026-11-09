//! Réglages de la sortie audio : volume, balance, filtre et gain.
//!
//! Comme sur le firmware d'origine, chacun peut changer en pleine lecture.
use crate::engine::storage::settings::{Choice, Settings};
use core::sync::atomic::{AtomicBool, Ordering};
use echo_sdk::audio::Rate;
use echo_sdk::bluetooth;
use echo_sdk::cs43131::{self, Filter, Gain};

const FILTERS: [Filter; 5] = [
    Filter::FastMinimumPhase,
    Filter::FastLinearPhase,
    Filter::SlowMinimumPhase,
    Filter::SlowLinearPhase,
    Filter::NoOversampling,
];

/// Vrai quand un casque Bluetooth est connecté. Les DAC restent allumés, comme sur
/// l'origine : on ignore si le module prend le son en numérique ou à leur sortie.
static TO_BLUETOOTH: AtomicBool = AtomicBool::new(false);
/// Vrai une fois les DAC allumés et réglés.
static DACS_READY: AtomicBool = AtomicBool::new(false);

/// Envoie le son vers le casque Bluetooth, ou le rend au jack. `silent` : rien ne joue,
/// le niveau du flux annoncé au casque est alors 0, comme sur le firmware d'origine.
pub fn route_to_bluetooth(on: bool, silent: bool, settings: &Settings) {
    TO_BLUETOOTH.store(on, Ordering::Relaxed);
    if on && silent {
        bluetooth::send(&[b'C', b'Y', b'0', 0, 0]);
    } else {
        apply_volume(settings);
    }
}

/// Applique le volume aux deux DAC avec la balance, et au casque s'il est connecté.
/// L'origine n'envoie le niveau au casque qu'au démarrage et à la pause ; nous l'envoyons
/// aussi à chaque changement, pour que les touches de volume agissent sur lui.
pub fn apply_volume(settings: &Settings) {
    let _ = cs43131::set_volume_balance(settings.attenuation(), settings.balance);
    if TO_BLUETOOTH.load(Ordering::Relaxed) {
        bluetooth::send(&[b'C', b'Y', b'0', settings.volume, 0]);
    }
}

/// Coupe le son le temps d'un changement. `apply_volume` le rétablit.
pub fn mute() {
    let _ = cs43131::mute();
}

/// Dit au casque si le son s'arrête : en pause ou à l'arrêt, le niveau du flux passe à zéro.
pub fn bluetooth_pause(paused: bool, settings: &Settings) {
    if TO_BLUETOOTH.load(Ordering::Relaxed) {
        bluetooth::send(&[b'C', b'Y', b'0', if paused { 0 } else { settings.volume }, 0]);
    }
}

/// Annonce aux DAC la fréquence du morceau.
pub fn set_rate(rate: Rate) {
    let _ = cs43131::set_rate(rate.dac_code());
}

/// Applique le filtre choisi.
pub fn apply_filter(settings: &Settings) {
    let _ = cs43131::set_filter(FILTERS[settings.get(Choice::Filter).min(FILTERS.len() - 1)]);
}

/// Applique le gain choisi.
pub fn apply_gain(settings: &Settings) {
    let _ = cs43131::set_gain(if settings.get(Choice::Gain) == 0 { Gain::Low } else { Gain::High });
}

/// Applique tous les réglages de sortie, au lancement d'un morceau.
pub fn apply(settings: &Settings) {
    if !DACS_READY.swap(true, Ordering::Relaxed) {
        let _ = cs43131::init();
    }
    apply_filter(settings);
    apply_gain(settings);
    apply_volume(settings);
}
