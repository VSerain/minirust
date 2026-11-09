//! Prise USB. Seule la présence du câble est gérée : le contrôleur USB reste à écrire.
use crate::reg;

const STATUS: u32 = 0x5001_00E8;
const VBUS: u32 = 1 << 1;

/// Vrai quand le connecteur reçoit du 5 V.
pub fn cable() -> bool {
    reg::read(STATUS) & VBUS != 0
}
