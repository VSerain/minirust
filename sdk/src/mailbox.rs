//! Messages entre les deux cœurs.
//!
//! Le SoC a deux Cortex-M3 : le cœur 0 (système) et le cœur 1 (décodage audio).
//! Ils s'échangent une commande et une donnée sur quatre canaux.
//! Ordre important : écrire la commande puis la donnée, car c'est l'écriture de la
//! donnée qui prévient l'autre cœur.
use crate::reg;

const BASE: u32 = 0x4011_0000;
const A2B_STATUS: u32 = BASE + 0x04;
/// Canaux vers le cœur 0 que celui-ci accepte. Un message sur un canal fermé ne laisse
/// aucune trace : sur le vrai lecteur, le « prêt » du cœur 1 se perdait ainsi.
const B2A_ENABLE: u32 = BASE + 0x28;
/// Ordre dans lequel l'origine ouvre ses quatre canaux, juste avant de lancer le cœur 1.
const ENABLE_ORDER: [u32; 4] = [0b0001, 0b1001, 0b1011, 0b1111];
const A2B_COMMAND: u32 = BASE + 0x08;
const B2A_STATUS: u32 = BASE + 0x2C;
const B2A_COMMAND: u32 = BASE + 0x30;

/// Envoie un message du cœur 0 vers le cœur 1.
pub fn send(channel: u32, command: u32, data: u32) {
    reg::write(A2B_COMMAND + 8 * channel, command);
    reg::write(A2B_COMMAND + 8 * channel + 4, data);
}

/// Récupère un message en attente pour le cœur 0, s'il y en a un.
pub fn receive(channel: u32) -> Option<(u32, u32)> {
    if reg::read(B2A_STATUS) & (1 << channel) == 0 {
        return None;
    }
    let message = (reg::read(B2A_COMMAND + 8 * channel), reg::read(B2A_COMMAND + 8 * channel + 4));
    reg::write(B2A_STATUS, 1 << channel);
    Some(message)
}

/// Efface tout message en attente, dans les deux sens, et ouvre les canaux vers le cœur 0.
/// À appeler avant de lancer le cœur 1 : il annonce qu'il est prêt aussitôt démarré.
pub fn reset() {
    reg::write(A2B_STATUS, 0xF);
    reg::write(B2A_STATUS, 0xF);
    for enabled in ENABLE_ORDER {
        reg::write(B2A_ENABLE, enabled);
    }
}

/// Messages en attente pour le cœur 0 (un bit par canal), pour un diagnostic.
pub fn status_to_core0() -> u32 {
    reg::read(B2A_STATUS)
}

/// Messages en attente pour le cœur 1 (un bit par canal), pour un diagnostic.
pub fn status_to_core1() -> u32 {
    reg::read(A2B_STATUS)
}
