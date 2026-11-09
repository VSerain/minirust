//! Contrôleur DMA système (DesignWare).
//!
//! Le DMA copie des données tout seul pendant que le CPU fait autre chose. On
//! l'utilise pour alimenter la sortie audio : il pousse les échantillons au rythme
//! de la lecture, sans occuper le processeur.
use crate::reg;

const BASE: u32 = 0x6000_0000;
const CHANNEL_STRIDE: u32 = 0x58;
const SAR: u32 = 0x00;
const DAR: u32 = 0x08;
const LLP: u32 = 0x10;
const CTL_LOW: u32 = 0x18;
const CTL_HIGH: u32 = 0x1C;
const MASK_TFR: u32 = BASE + 0x310;
const CLEAR_TFR: u32 = BASE + 0x338;
const DMA_CONFIG: u32 = BASE + 0x398;
const CHANNEL_ENABLE: u32 = BASE + 0x3A0;

/// Taille maximale d'un transfert, en éléments.
pub const MAX_BLOCK: u32 = 0xFF8;

const WIDTH_32: u32 = 2;
const DST_WIDTH_SHIFT: u32 = 1;
const SRC_WIDTH_SHIFT: u32 = 4;
const DST_FIXED: u32 = 2 << 7;
const MEMORY_TO_PERIPHERAL: u32 = 1 << 20;

/// Lance la copie de `words` mots de la mémoire vers la FIFO d'un périphérique.
pub fn to_peripheral(channel: u32, source: *const u32, target: u32, words: u32) {
    let base = BASE + channel * CHANNEL_STRIDE;
    reg::write(CLEAR_TFR, 1 << channel);
    reg::write(base + SAR, source as u32);
    reg::write(base + DAR, target);
    reg::write(base + LLP, 0);
    reg::write(base + CTL_LOW, WIDTH_32 << DST_WIDTH_SHIFT | WIDTH_32 << SRC_WIDTH_SHIFT | DST_FIXED | MEMORY_TO_PERIPHERAL);
    reg::write(base + CTL_HIGH, words);
    reg::write(DMA_CONFIG, 1);
    reg::write(CHANNEL_ENABLE, 0x101 << channel);
}

/// Lève une interruption à la fin de chaque transfert de ce canal. Le bit du dessus
/// autorise l'écriture du bit de masque.
pub fn notify(channel: u32) {
    reg::write(MASK_TFR, 0x101 << channel);
}

/// Baisse l'interruption de fin de transfert.
pub fn acknowledge(channel: u32) {
    reg::write(CLEAR_TFR, 1 << channel);
}
