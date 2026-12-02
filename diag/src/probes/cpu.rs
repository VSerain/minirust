//! Le processeur : ce qu'il dit être, et à quelle vitesse il tourne vraiment.
use minirust_sdk::{clock, cpu};

/// Fabricant ARM dans `CPUID`.
const IMPLEMENTER_ARM: u32 = 0x41;
/// Numéros de modèle ARM des cœurs Cortex-M qu'on peut croiser.
const PART_CORTEX_M0: u32 = 0xC20;
const PART_CORTEX_M3: u32 = 0xC23;
const PART_CORTEX_M4: u32 = 0xC24;

pub struct Cpu {
    /// Le registre `CPUID` tel quel.
    pub id: u32,
    /// Nom du cœur, s'il est connu.
    pub name: Option<&'static str>,
    /// Révision : le `r` et le `p` de « r1p1 ».
    pub variant: u32,
    pub revision: u32,
    /// Le registre `STCALIB`, qui décrit l'horloge de référence.
    pub calibration: u32,
    pub reference_hz: Option<u32>,
    /// Fréquence mesurée ; `None` si la puce n'offre pas de quoi mesurer.
    pub measured_hz: Option<u32>,
    /// Fréquence que le SDK croit avoir réglée.
    pub configured_hz: u32,
}

fn name(id: u32) -> Option<&'static str> {
    if id >> 24 != IMPLEMENTER_ARM {
        return None;
    }
    match id >> 4 & 0xFFF {
        PART_CORTEX_M0 => Some("CORTEX-M0"),
        PART_CORTEX_M3 => Some("CORTEX-M3"),
        PART_CORTEX_M4 => Some("CORTEX-M4"),
        _ => None,
    }
}

/// Mesure tout. Reprend SysTick : `clock::start` est rappelé avant de rendre la main.
pub fn measure() -> Cpu {
    let id = cpu::id();
    let measured_hz = cpu::measure_hz();
    clock::start();
    Cpu {
        id,
        name: name(id),
        variant: id >> 20 & 0xF,
        revision: id & 0xF,
        calibration: cpu::calibration(),
        reference_hz: cpu::reference_hz(),
        measured_hz,
        configured_hz: unsafe { core::ptr::read_volatile(core::ptr::addr_of!(clock::CORE_HZ)) },
    }
}
