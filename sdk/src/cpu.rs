//! Identité du processeur, et mesure de sa vraie fréquence.
//!
//! La mesure compte les cycles du cœur (compteur DWT) pendant que SysTick avance sur
//! l'horloge de référence externe, si la puce en câble une : `STCALIB` dit si elle existe et
//! combien de ses coups font 10 ms. Sans elle, ou sans compteur de cycles, rien n'est mesurable.
use crate::reg;

const CPUID: u32 = 0xE000_ED00;
const SYST_CSR: u32 = 0xE000_E010;
const SYST_RVR: u32 = 0xE000_E014;
const SYST_CVR: u32 = 0xE000_E018;
const SYST_CALIB: u32 = 0xE000_E01C;
const DEMCR: u32 = 0xE000_EDFC;
const DWT_CTRL: u32 = 0xE000_1000;
const DWT_CYCCNT: u32 = 0xE000_1004;

const TRACE_ENABLE: u32 = 1 << 24;
const CYCLE_COUNTER_ENABLE: u32 = 1;
/// SysTick en marche, sans interruption, sur l'horloge de référence (bit 2 à 0).
const SYSTICK_ON_REFERENCE: u32 = 0b001;
const SYSTICK_MAX: u32 = 0x00FF_FFFF;
const CALIB_NO_REFERENCE: u32 = 1 << 31;
const CALIB_TEN_MS: u32 = 0x00FF_FFFF;
const TEN_MS_PER_SECOND: u64 = 100;
/// Durée de la mesure, en dizaines de millisecondes de référence.
const MEASURE_TEN_MS: u32 = 10;
/// Tours de boucle au-delà desquels on renonce : SysTick n'avance pas.
const GIVE_UP_LOOPS: u32 = 50_000_000;

/// Le registre `CPUID` : fabricant, modèle et révision du cœur.
pub fn id() -> u32 {
    reg::read(CPUID)
}

/// Ce que dit le registre `STCALIB` de l'horloge de référence de SysTick.
pub fn calibration() -> u32 {
    reg::read(SYST_CALIB)
}

/// Fréquence de l'horloge de référence de SysTick, si la puce la déclare.
pub fn reference_hz() -> Option<u32> {
    let calib = calibration();
    let ten_ms = calib & CALIB_TEN_MS;
    (calib & CALIB_NO_REFERENCE == 0 && ten_ms != 0).then_some(ten_ms * TEN_MS_PER_SECOND as u32)
}

/// Mesure la fréquence du cœur en Hz, si c'est possible. Reprend SysTick pour elle :
/// appeler `clock::start` ensuite.
pub fn measure_hz() -> Option<u32> {
    let reference = reference_hz()?;
    reg::modify(DEMCR, |value| value | TRACE_ENABLE);
    reg::write(DWT_CYCCNT, 0);
    reg::modify(DWT_CTRL, |value| value | CYCLE_COUNTER_ENABLE);
    reg::write(SYST_CSR, 0);
    reg::write(SYST_RVR, SYSTICK_MAX);
    reg::write(SYST_CVR, 0);
    reg::write(SYST_CSR, SYSTICK_ON_REFERENCE);
    let wanted = reference / TEN_MS_PER_SECOND as u32 * MEASURE_TEN_MS;
    let start_count = reg::read(SYST_CVR);
    let start_cycles = reg::read(DWT_CYCCNT);
    let mut elapsed = 0;
    let mut loops = 0;
    while elapsed < wanted {
        // SysTick décompte, et repart de SYSTICK_MAX après zéro.
        elapsed = start_count.wrapping_sub(reg::read(SYST_CVR)) & SYSTICK_MAX;
        loops += 1;
        if loops > GIVE_UP_LOOPS {
            reg::write(SYST_CSR, 0);
            return None;
        }
    }
    let cycles = reg::read(DWT_CYCCNT).wrapping_sub(start_cycles);
    reg::write(SYST_CSR, 0);
    if cycles == 0 {
        return None;
    }
    Some((cycles as u64 * reference as u64 / elapsed as u64) as u32)
}
