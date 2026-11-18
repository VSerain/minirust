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
const CFG_LOW: u32 = 0x40;
const CFG_HIGH: u32 = 0x44;
const MASK_TFR: u32 = BASE + 0x310;
const CLEAR_TFR: u32 = BASE + 0x338;
const DMA_CONFIG: u32 = BASE + 0x398;
const CHANNEL_ENABLE: u32 = BASE + 0x3A0;

/// Taille maximale d'un transfert, en éléments.
pub const MAX_BLOCK: u32 = 0xFF8;

const INTERRUPT_ENABLE: u32 = 1;
const WIDTH_32: u32 = 2;
const DST_WIDTH_SHIFT: u32 = 1;
const SRC_WIDTH_SHIFT: u32 = 4;
const DST_FIXED: u32 = 2 << 7;
/// Rafales de 8 éléments, côté destination et côté source.
const BURST_8: u32 = 2;
const DST_BURST_SHIFT: u32 = 11;
const SRC_BURST_SHIFT: u32 = 14;
const MEMORY_TO_PERIPHERAL: u32 = 1 << 20;
/// La destination est sur le maître AHB 1, celui des périphériques.
const DST_MASTER_1: u32 = 1 << 23;
/// `CFG_LO` : priorité 2, handshake logiciel côté mémoire, matériel côté périphérique.
const CFG_LOW_TO_PERIPHERAL: u32 = 0x840;
/// `CFG_HI` : contrôle de flux et FIFO comme l'origine, numéro de handshake à partir du bit 11.
const CFG_HIGH_BASE: u32 = 0x7;
const DST_HANDSHAKE_SHIFT: u32 = 11;

/// Lance la copie de `words` mots de la mémoire vers la FIFO d'un périphérique, au rythme
/// de son handshake matériel `handshake` (2 pour l'émission I2S1).
///
/// Réglages relevés sur l'origine : sans handshake matériel, le vrai contrôleur n'avance pas,
/// et sans `INTERRUPT_ENABLE` il ne lève jamais la fin de transfert. L'émulateur les laissait
/// passer, puis les exige depuis le premier essai sur un vrai lecteur.
pub fn to_peripheral(channel: u32, source: *const u32, target: u32, words: u32, handshake: u32) {
    let base = BASE + channel * CHANNEL_STRIDE;
    reg::write(CLEAR_TFR, 1 << channel);
    reg::write(base + SAR, source as u32);
    reg::write(base + DAR, target);
    reg::write(base + CFG_LOW, CFG_LOW_TO_PERIPHERAL);
    reg::write(base + CFG_HIGH, CFG_HIGH_BASE | handshake << DST_HANDSHAKE_SHIFT);
    reg::write(
        base + CTL_LOW,
        INTERRUPT_ENABLE
            | WIDTH_32 << DST_WIDTH_SHIFT
            | WIDTH_32 << SRC_WIDTH_SHIFT
            | DST_FIXED
            | BURST_8 << DST_BURST_SHIFT
            | BURST_8 << SRC_BURST_SHIFT
            | MEMORY_TO_PERIPHERAL
            | DST_MASTER_1,
    );
    reg::write(base + CTL_HIGH, words);
    reg::write(base + LLP, 0);
    reg::write(DMA_CONFIG, 1);
    reg::write(CHANNEL_ENABLE, 0x101 << channel);
}

/// Lève une interruption à la fin de chaque transfert de ce canal. Le bit du dessus
/// autorise l'écriture du bit de masque.
pub fn notify(channel: u32) {
    reg::write(MASK_TFR, 0x101 << channel);
}

/// Vrai tant que le canal transfère : le contrôleur l'éteint lui-même à la fin.
pub fn is_running(channel: u32) -> bool {
    reg::read(CHANNEL_ENABLE) & (1 << channel) != 0
}

/// Baisse l'interruption de fin de transfert.
pub fn acknowledge(channel: u32) {
    reg::write(CLEAR_TFR, 1 << channel);
}
