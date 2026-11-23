//! Les deux DAC CS43131, un par voie (gauche et droite), sur le bus I2C0.
//!
//! Le DAC transforme le son numérique en signal analogique. C'est lui qui gère le
//! volume : la balance consiste simplement à atténuer une voie plus que l'autre.
//! Ses registres ont des adresses de 24 bits, appelées MAP.
use crate::gpio::Pin;
use crate::i2c::{self, Error, I2C0};
use crate::clock;

/// Haute seulement pendant la mise en route : l'origine la remet à 0 une fois les puces
/// réglées, et le son continue. Ce n'est donc pas leur alimentation ; son rôle exact est
/// inconnu.
const STARTUP: Pin = Pin::new(2, 0);
const RESET: Pin = Pin::new(2, 1);
const ENABLE: Pin = Pin::new(2, 2);
/// GPIO1.4 : l'origine la met à 0 en allumant les DAC, puis à 1 54 ms après leur table de
/// réglages, avant le son. Sans doute l'ampli casque ou une sourdine ; rôle à confirmer.
const OUTPUT: Pin = Pin::new(1, 4);
/// GRF : GPIO1.4 en GPIO, écrit par l'origine juste avant.
const GRF_OUTPUT_PIN: u32 = 0x5001_0020;
const OUTPUT_PIN_GPIO: u32 = 0x0300_0000;
const OUTPUT_DELAY_MS: u32 = 54;
/// GPIO2.14 : haute depuis le démarrage du lecteur. L'origine la baisse ~58 ms pendant le
/// lancement du premier flux, et la remonte juste après avoir baissé `STARTUP` : sans doute
/// une sourdine de la sortie casque contre le claquement de mise en route. Rôle à confirmer.
const QUIET: Pin = Pin::new(2, 14);
pub const QUIET_MS: u32 = 58;
const RESET_PULSES: u32 = 1;
const POWER_PAUSE_MS: u32 = 54;
const AMPLIFIER_PAUSE_MS: u32 = 8;
/// L'origine attend 1,4 ms, 0,6 ms puis 5,4 ms entre ces étapes ; 10 ms laissent de la marge.
const RESET_MS: u32 = 10;

pub const LEFT: u8 = 0x60;
pub const RIGHT: u8 = 0x66;
const PCM_VOLUME_B: u32 = 0x090001;
const PCM_VOLUME_A: u32 = 0x090002;
const CONTROL_AUTO_INCREMENT: u8 = 0x01;

/// L'atténuation se compte par pas de 0,5 dB ; cette valeur coupe le son.
pub const MUTED: u8 = 0xFF;

/// Réglages écrits au premier morceau par le firmware d'origine : adresse, puis valeur pour
/// la puce de gauche et celle de droite.
const INIT: &[(u32, u8, u8)] = &[
    (0x0B0000, 0x1F, 0x1F),
    (0x020052, 0x02, 0x02),
    (0x0F0010, 0xE7, 0xE7),
    (0x020000, 0xF6, 0xF6),
    (0x01000C, 0x04, 0x04),
    (0x040010, 0x01, 0x01),
    (0x040011, 0x00, 0x00),
    (0x040012, 0x08, 0x08),
    (0x040013, 0x00, 0x00),
    (0x040014, 0x1F, 0x1F),
    (0x040015, 0x00, 0x00),
    (0x040016, 0x3F, 0x3F),
    (0x040017, 0x00, 0x00),
    (0x040018, 0x0C, 0x0C),
    (0x040019, 0x0A, 0x0A),
    (0x050000, 0x00, 0x00),
    (0x050001, 0x00, 0x00),
    (0x05000A, 0x07, 0x0F),
    (0x05000B, 0x07, 0x0F),
    (0x090000, 0x02, 0x02),
    (0x090001, 0x00, 0x00),
    (0x090002, 0x00, 0x00),
    (0x090003, 0xEC, 0xEC),
    (0x090004, 0x00, 0x00),
    (0x180009, 0x2F, 0x2F),
    (0x18000A, 0xB4, 0xB4),
    (0x18000B, 0x25, 0x25),
    (0x18000C, 0x80, 0x80),
    (0x18000F, 0x55, 0x55),
    (0x180010, 0xFA, 0xFA),
    (0x180019, 0x2F, 0x2F),
    (0x18001A, 0xB4, 0xB4),
    (0x18001B, 0x25, 0x25),
    (0x18001C, 0x80, 0x80),
    (0x18001F, 0x4E, 0x4E),
    (0x180020, 0xFD, 0xFD),
    (0x180029, 0x2F, 0x2F),
    (0x18002A, 0xB4, 0xB4),
    (0x18002B, 0x25, 0x25),
    (0x18002C, 0x80, 0x80),
    (0x18002F, 0x7C, 0x7C),
    (0x180030, 0xFD, 0xFD),
    (0x180039, 0x2F, 0x2F),
    (0x18003A, 0xB4, 0xB4),
    (0x18003B, 0x25, 0x25),
    (0x18003C, 0x80, 0x80),
    (0x18003F, 0x52, 0x52),
    (0x180040, 0xFE, 0xFE),
    (0x0B0000, 0x1F, 0x1F),
    (0x080000, 0x31, 0x31),
    (0x0D0000, 0x04, 0x04),
    (0x0D0001, 0x00, 0x00),
    (0x0F0010, 0x87, 0x87),
    (0x0F0011, 0x07, 0x07),
    (0x010006, 0x04, 0x04),
    (0x01000D, 0x02, 0x02),
    (0x010010, 0x99, 0x99),
    (0x180000, 0x45, 0x45),
    (0x010010, 0x00, 0x00),
    (0x020000, 0xB6, 0xB6),
    (0x010010, 0x99, 0x99),
    (0x080032, 0x20, 0x20),
    (0x020000, 0xA6, 0xA6),
    (0x080032, 0x00, 0x00),
    (0x010010, 0x00, 0x00),
];

/// Réglages que l'origine écrit une fois l'horloge audio en route (`prepare_output`, `release_output`).
const SERIAL_PORT: &[(u32, u8, u8)] = &[(0x05000A, 0x07, 0x0F), (0x05000B, 0x07, 0x0F)];
/// Volume d'attente de l'origine, avant le vrai volume.
const START_ATTENUATION: u8 = 0x69;

/// Met les deux puces en route et sort leur reset, dans l'ordre du firmware d'origine.
fn power_on() {
    crate::reg::write(GRF_OUTPUT_PIN, OUTPUT_PIN_GPIO);
    OUTPUT.output(false);
    STARTUP.output(true);
    RESET.output(true);
    ENABLE.output(true);
    clock::delay_ms(RESET_MS);
    // Une impulsion basse, une haute, puis la ligne reste basse : relevé sur l'origine.
    for _ in 0..RESET_PULSES {
        RESET.output(false);
        clock::delay_ms(RESET_MS);
        RESET.output(true);
        clock::delay_ms(RESET_MS);
    }
    RESET.output(false);
    clock::delay_ms(RESET_MS);
}

/// Allume les puces et envoie leurs réglages de démarrage.
pub fn init() -> Result<(), Error> {
    power_on();
    i2c::setup_i2c0();
    for (map, left, right) in INIT {
        write(LEFT, *map, *left)?;
        write(RIGHT, *map, *right)?;
        clock::delay_ms(pause_after(*map, *left));
    }
    clock::delay_ms(OUTPUT_DELAY_MS);
    OUTPUT.set(true);
    Ok(())
}

/// Fin de la mise en route, première moitié : l'horloge audio a tourné à vide puis s'est
/// arrêtée (`audio::pause_clock`). Comme l'origine : port série, fréquence, volume
/// d'attente, puis sourdine `QUIET` avant de relancer l'horloge. Nous lancions le son avant
/// l'horloge : claquement, et premier morceau parfois abîmé sur le vrai lecteur.
pub fn prepare_output(rate_code: u8) -> Result<(), Error> {
    serial_port()?;
    set_rate(rate_code)?;
    set_volume(LEFT, START_ATTENUATION)?;
    set_volume(RIGHT, START_ATTENUATION)?;
    QUIET.output(false);
    Ok(())
}

/// GRF : GPIO2.0 puis GPIO2.14 en simples GPIO, écrits par l'origine avant de les basculer.
const GRF_ROUTE_PINS: [(u32, u32); 2] = [(0x5001_0040, 0x0003_0000), (0x5001_0044, 0x3000_0000)];

/// Envoie le son vers le module Bluetooth (vrai) ou vers le jack. Relevé sur l'origine à la
/// connexion d'un casque : `STARTUP` (GPIO2.0) monte et `QUIET` (GPIO2.14) descend. GPIO2.0
/// aiguillerait donc l'I2S vers le module, et GPIO2.14 couperait la sortie jack. Le retour au
/// jack (l'inverse) est déduit : c'est l'état de l'origine pendant une lecture normale.
pub fn route_to_bluetooth(on: bool) {
    for (address, value) in GRF_ROUTE_PINS {
        crate::reg::write(address, value);
    }
    STARTUP.output(on);
    QUIET.output(!on);
}

/// Seconde moitié, l'horloge audio relancée juste avant : on lâche `STARTUP`, puis la
/// sourdine. L'origine laisse ~58 ms sous sourdine, horloge arrêtée, avant la relance.
pub fn release_output(to_bluetooth: bool) -> Result<(), Error> {
    serial_port()?;
    // L'origine choisit ici la sortie selon qu'un casque est connecté (overlay 33,
    // `0x03088D64`) : vers le module, ou vers le jack. Passer par le jack puis revenir au
    // module, au moment où l'horloge démarre, laissait le casque muet sur le vrai lecteur.
    route_to_bluetooth(to_bluetooth);
    Ok(())
}

fn serial_port() -> Result<(), Error> {
    for (map, left, right) in SERIAL_PORT {
        write(LEFT, *map, *left)?;
        write(RIGHT, *map, *right)?;
    }
    Ok(())
}

/// Pauses de l'origine dans la table (relevées sur MINIV400 au premier morceau) : 54 ms
/// après chaque écriture de `0x0B0000`, 7,3 ms après la mise en route de l'ampli casque
/// (`0x020000 = 0xA6`). Sans elles, sur le vrai lecteur, le premier morceau après
/// l'allumage grésillait, les suivants (DAC déjà réglés) étaient propres.
fn pause_after(map: u32, value: u8) -> u32 {
    match (map, value) {
        (0x0B0000, _) => POWER_PAUSE_MS,
        (0x020000, 0xA6) => AMPLIFIER_PAUSE_MS,
        _ => 0,
    }
}

/// Écrit un registre, désigné par son adresse MAP de 24 bits.
pub fn write(chip: u8, map: u32, value: u8) -> Result<(), Error> {
    i2c::write(I2C0, chip, &[(map >> 16) as u8, (map >> 8) as u8, map as u8, CONTROL_AUTO_INCREMENT, value])
}

/// Lit un registre.
pub fn read(chip: u8, map: u32) -> Result<u8, Error> {
    i2c::write(I2C0, chip, &[(map >> 16) as u8, (map >> 8) as u8, map as u8, CONTROL_AUTO_INCREMENT])?;
    let mut value = [0];
    i2c::read(I2C0, chip, &mut value)?;
    Ok(value[0])
}

/// Règle le volume numérique d'une puce (0 = le plus fort).
pub fn set_volume(chip: u8, attenuation: u8) -> Result<(), Error> {
    write(chip, PCM_VOLUME_B, attenuation)?;
    write(chip, PCM_VOLUME_A, attenuation)
}

/// Coupe le son des deux puces. Le volume suivant le rétablit.
pub fn mute() -> Result<(), Error> {
    set_volume(LEFT, MUTED)?;
    set_volume(RIGHT, MUTED)
}

/// Règle les deux voies avec un écart de `balance` pas (positif : favorise la droite).
///
/// Essai sur le vrai lecteur (balance vers L : son plus fort à droite avec l'inverse) : la
/// puce `LEFT` (0x60) sort l'oreille gauche. Une balance vers la droite l'atténue donc.
pub fn set_volume_balance(attenuation: u8, balance: i8) -> Result<(), Error> {
    let left = attenuation.saturating_add(balance.max(0) as u8);
    let right = attenuation.saturating_add((-balance.max(i8::MIN + 1)).max(0) as u8);
    set_volume(LEFT, left)?;
    set_volume(RIGHT, right)
}

/// Filtre numérique du DAC, valeurs du registre relevées sur le firmware d'origine.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    FastMinimumPhase,
    FastLinearPhase,
    SlowMinimumPhase,
    SlowLinearPhase,
    /// Suréchantillonnage désactivé.
    NoOversampling,
}

/// Gain de la sortie casque.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Gain {
    Low,
    High,
}

const MAP_FILTER: u32 = 0x09_0000;
const MAP_RATE: u32 = 0x01_000B;
const MAP_GAIN: u32 = 0x08_0000;

/// Annonce la fréquence d'échantillonnage aux deux puces.
pub fn set_rate(code: u8) -> Result<(), Error> {
    write(LEFT, MAP_RATE, code)?;
    write(RIGHT, MAP_RATE, code)
}

/// Choisit le filtre numérique des deux puces.
pub fn set_filter(filter: Filter) -> Result<(), Error> {
    let value = match filter {
        Filter::FastMinimumPhase => 0x02,
        Filter::FastLinearPhase => 0x42,
        Filter::SlowMinimumPhase => 0x82,
        Filter::SlowLinearPhase => 0xC2,
        Filter::NoOversampling => 0x22,
    };
    write(LEFT, MAP_FILTER, value)?;
    write(RIGHT, MAP_FILTER, value)
}

/// Choisit le gain casque des deux puces.
pub fn set_gain(gain: Gain) -> Result<(), Error> {
    let value = match gain {
        Gain::Low => 0x10,
        Gain::High => 0x31,
    };
    write(LEFT, MAP_GAIN, value)?;
    write(RIGHT, MAP_GAIN, value)
}
