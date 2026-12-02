//! Réglages de la sortie audio : volume, balance, filtre et gain.
//!
//! Comme sur le firmware d'origine, chacun peut changer en pleine lecture.
use crate::engine::storage::settings::{Choice, Settings};
use core::sync::atomic::{AtomicBool, Ordering};
use minirust_sdk::audio::Rate;
use minirust_sdk::bluetooth;
use minirust_sdk::cs43131::{self, Filter, Gain};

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
/// Dernier niveau annoncé au casque, à répéter quand le son se met à circuler.
static LEVEL: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);

/// Niveau du flux annoncé au casque quand le son part : l'origine envoie toujours 30, jamais
/// le volume (overlay 84, `0x0307C8A6`). Le volume du casque se règle de son côté.
const FLOWING_LEVEL: u8 = 30;

/// Annonce au casque le niveau du flux (`CY0`) : 0 à l'arrêt, `FLOWING_LEVEL` sinon.
fn send_level(level: u8) {
    let level = if level == 0 { 0 } else { FLOWING_LEVEL };
    LEVEL.store(level, Ordering::Relaxed);
    bluetooth::send(&[b'C', b'Y', b'0', level, 0]);
}

/// Vrai si le son part vers un casque Bluetooth.
pub fn to_bluetooth() -> bool {
    TO_BLUETOOTH.load(Ordering::Relaxed)
}

/// Le son vient de se mettre à circuler (lancement, reprise) : le niveau est annoncé à nouveau.
/// Le vrai module ne démarre le flux vers le casque que si on le lui annonce pendant que le
/// son circule ; annoncé juste avant, il l'acceptait (`CYOK`) mais le casque restait muet
/// jusqu'à un appui sur sa touche lecture. L'origine l'envoie deux fois, le second tombant
/// une fois le son parti.
pub fn stream_flowing() {
    let level = LEVEL.load(Ordering::Relaxed);
    if TO_BLUETOOTH.load(Ordering::Relaxed) && level != 0 {
        send_level(level);
    }
}
/// Vrai une fois les DAC allumés et réglés.
static DACS_READY: AtomicBool = AtomicBool::new(false);

/// Envoie le son vers le casque Bluetooth, ou le rend au jack. `silent` : rien ne joue,
/// le niveau du flux annoncé au casque est alors 0, comme sur le firmware d'origine.
pub fn route_to_bluetooth(on: bool, silent: bool, settings: &Settings) {
    TO_BLUETOOTH.store(on, Ordering::Relaxed);
    // Le son lui-même : vers le module, jack coupé, comme l'origine. Sans cela, sur le vrai
    // lecteur, le casque était connecté mais le son restait sur le jack.
    cs43131::route_to_bluetooth(on);
    if on && silent {
        send_level(0);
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
        send_level(settings.volume);
    }
}

/// Coupe le son le temps d'un changement. `apply_volume` le rétablit.
pub fn mute() {
    let _ = cs43131::mute();
}

/// Dit au casque si le son s'arrête : en pause ou à l'arrêt, le niveau du flux passe à zéro.
pub fn bluetooth_pause(paused: bool, settings: &Settings) {
    if TO_BLUETOOTH.load(Ordering::Relaxed) {
        send_level(if paused { 0 } else { settings.volume });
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

/// Allume et règle les DAC la première fois. Comme l'origine, avant de lancer l'horloge
/// audio (PLL et I2S), juste avant. Essai sur le vrai lecteur : allumés dès l'écran de
/// démarrage, longtemps avant la première horloge audio, le premier morceau grésillait.
/// Vrai si on vient de les allumer : `finish_power_up` doit suivre, horloge lancée.
pub fn power_up() -> bool {
    if DACS_READY.swap(true, Ordering::Relaxed) {
        return false;
    }
    let _ = cs43131::init();
    true
}

/// Horloge à vide avant de finir la mise en route : l'origine la laisse tourner ~67 ms.
const CLOCK_ONLY_MS: u32 = 67;

/// Termine la mise en route des DAC, l'horloge audio tournant déjà, comme l'origine :
/// horloge à vide, arrêt de l'I2S, réglages sous sourdine, relance de l'I2S, puis le son.
/// Au morceau suivant, l'horloge relancée rendait le son propre : sans cet arrêt-relance,
/// le premier morceau après l'allumage grésillait encore parfois sur le vrai lecteur.
pub fn finish_power_up(rate: Rate) {
    minirust_sdk::clock::delay_ms(CLOCK_ONLY_MS);
    minirust_sdk::audio::pause_clock();
    let _ = cs43131::prepare_output(rate.dac_code());
    minirust_sdk::clock::delay_ms(cs43131::QUIET_MS);
    minirust_sdk::audio::start(rate);
    let _ = cs43131::release_output(TO_BLUETOOTH.load(Ordering::Relaxed));
}

/// Applique tous les réglages de sortie, au lancement d'un morceau.
pub fn apply(settings: &Settings) {
    apply_filter(settings);
    apply_gain(settings);
    apply_volume(settings);
}
