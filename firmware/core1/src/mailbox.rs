//! Mailbox vue du cœur 1 : mêmes registres que le cœur 0 (`sdk/src/mailbox.rs`), l'autre sens.
//! Avec notre échange (`core1_api`), elle ne sert plus qu'à annoncer « prêt » au démarrage,
//! et, dans l'autre sens, à réveiller le cœur 1 (`api::WAKE`), comme les décodeurs d'origine : le cœur 0 attend ce message avant de parler. C'est
//! l'écriture de la donnée qui prévient l'autre cœur, d'où l'ordre commande puis donnée.

const BASE: u32 = 0x4011_0000;
/// Canaux vers le cœur 1 qu'il accepte.
const TO_CORE1_ENABLE: u32 = BASE + 0x00;
/// Messages du cœur 0 en attente (un bit par canal ; écrire 1 efface).
const TO_CORE1_STATUS: u32 = BASE + 0x04;
const TO_CORE0_COMMAND: u32 = BASE + 0x30;
const ALL_CHANNELS: u32 = 0xF;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Control = 0,
}

fn write(address: u32, value: u32) {
    unsafe { core::ptr::write_volatile(address as *mut u32, value) }
}

/// Accepte les messages du cœur 0.
pub fn open() {
    write(TO_CORE1_ENABLE, ALL_CHANNELS);
}

/// Oublie les messages du cœur 0 : ils ne servent qu'à réveiller le cœur 1
/// (`sleep_until`), leur contenu ne compte pas.
pub fn clear() {
    write(TO_CORE1_STATUS, ALL_CHANNELS);
}

pub fn send(channel: Channel, command: u32, data: u32) {
    // Ce que le cœur 1 a écrit en RAM doit être en place avant le message.
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    let at = TO_CORE0_COMMAND + 8 * channel as u32;
    write(at, command);
    write(at + 4, data);
}
