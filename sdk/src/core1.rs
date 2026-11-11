//! Second cœur, dédié au décodage audio.
//!
//! Il est tenu en reset jusqu'à ce que le cœur 0 ait copié son programme dans sa
//! RAM. Il démarre alors sur le vecteur placé au début de `CODE`.
use crate::reg;

/// Adresse du programme du cœur 1, avec sa pile et son point d'entrée au début.
pub const CODE: u32 = 0x0100_0000;
/// Adresse de ses données.
pub const DATA: u32 = 0x0102_0000;

/// Taille de sa RAM, à partir de `CODE`.
pub const RAM_BYTES: usize = 0x6_0000;

const CRU: u32 = 0x4018_0000;
/// Registre de reset du cœur 1 lui-même (bit 2), à masque d'écriture.
const CORE_RESET: u32 = CRU + 0xCC;
const RESET_RELEASE: u32 = 0x0004_0000;
const RESET_HOLD: u32 = 0x0004_0004;

/// Horloges ouvertes et resets relâchés par l'origine juste avant de copier le programme
/// du cœur 1 (à 28,39 s dans le parcours de lecture), dans le même ordre : sa RAM (`0x8C`
/// bits 0 à 7), le cœur (`0x8C` bit 8, `0x90` bit 12), et des blocs voisins, sans doute ses
/// accélérateurs et son DMA. Écritures à masque : 1 dans les 16 bits du haut choisit le
/// bit, 0 dans le bas l'ouvre ou le relâche. L'émulateur ignore horloges et resets : sans
/// cette liste, la copie du programme marchait chez lui et pas forcément ailleurs.
const POWER_UP: &[(u32, u32)] = &[
    // Écrit à 2 au démarrage, remis à 0 ici par l'origine ; rôle inconnu.
    (0x5002_000C, 0),
    (CRU + 0xA4, 0x0004_0000),
    (CRU + 0x90, 0x1000_0000),
    (CRU + 0x8C, 0x0001_0000),
    (CRU + 0x8C, 0x0002_0000),
    (CRU + 0x8C, 0x0004_0000),
    (CRU + 0x8C, 0x0008_0000),
    (CRU + 0x8C, 0x0010_0000),
    (CRU + 0x8C, 0x0020_0000),
    (CRU + 0x8C, 0x0040_0000),
    (CRU + 0x8C, 0x0080_0000),
    (CRU + 0x8C, 0x0100_0000),
    (CRU + 0x90, 0x0001_0000),
    (CRU + 0x90, 0x0002_0000),
    (CRU + 0x90, 0x0004_0000),
    (CRU + 0x90, 0x0008_0000),
    (CRU + 0x90, 0x0100_0000),
    (CRU + 0x90, 0x0200_0000),
    (CRU + 0x90, 0x0400_0000),
    (CRU + 0x90, 0x1000_0000),
    (CRU + 0x80, 0x0004_0000),
    (CRU + 0xC4, 0x4000_0000),
    (CRU + 0xCC, 0x0040_0000),
    (CRU + 0xC8, 0x0001_0000),
    (CRU + 0xC8, 0x0002_0000),
    (CRU + 0xC8, 0x0004_0000),
    (CRU + 0x9C, 0xFFFF_0000),
    (CRU + 0xC0, 0x4000_0000),
    (CRU + 0xC0, 0x8000_0000),
    (CRU + 0x80, 0x0004_0000),
];

/// Arrête le cœur 1 et alimente sa RAM : à appeler avant d'y copier son programme.
pub fn hold() {
    for (address, value) in POWER_UP {
        reg::write(*address, *value);
    }
    reg::write(CORE_RESET, RESET_HOLD);
}

/// Démarre le cœur 1, sur le programme copié depuis `hold`.
pub fn release() {
    reg::write(CORE_RESET, RESET_RELEASE);
}
