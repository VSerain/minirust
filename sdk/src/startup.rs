//! Reprise du processeur des mains du chargeur, en tout premier.
//!
//! Le chargeur de la puce copie le code et les données du module 0, puis saute au point
//! d'entrée en laissant derrière lui son propre état : SysTick et des interruptions encore
//! actifs, sa table de vecteurs, peut-être une exception en cours, et une BSS non remise à
//! zéro. Sur un vrai lecteur, le firmware de diagnostic s'arrêtait ainsi avant même d'allumer
//! le rétroéclairage, alors qu'une sonde qui masquait les interruptions démarrait.
//!
//! `take_over` refait ce que fait le premier code de l'origine (relevé à `0x03056540` dans
//! MINIV400), dans le même ordre : gestionnaires de fautes, SysTick et interruptions coupés,
//! BSS mise à zéro, puis état d'exception effacé. La table de vecteurs est installée ensuite
//! par `interrupts::start`.
use crate::reg;
use core::arch::asm;

const SHCSR: u32 = 0xE000_ED24;
const SYST_CSR: u32 = 0xE000_E010;
const NVIC_DISABLE: u32 = 0xE000_E180;
const NVIC_UNPEND: u32 = 0xE000_E280;
const NVIC_WORDS: u32 = 8;
const AIRCR: u32 = 0xE000_ED0C;
/// Clé d'écriture d'`AIRCR`, et VECTCLRACTIVE : oublie les exceptions actives.
const CLEAR_ACTIVE: u32 = 0x05FA_0002;

extern "C" {
    static mut __bss_start: u32;
    static mut __bss_end: u32;
}

/// À appeler en toute première instruction du point d'entrée, avant tout accès à une
/// variable globale.
///
/// # Safety
/// Efface toute la BSS : rien ne doit encore s'en servir.
#[inline(always)]
pub unsafe fn take_over() {
    asm!("cpsid i");
    reg::write(SHCSR, 0);
    reg::write(SYST_CSR, 0);
    for word in 0..NVIC_WORDS {
        reg::write(NVIC_DISABLE + 4 * word, u32::MAX);
        reg::write(NVIC_UNPEND + 4 * word, u32::MAX);
    }
    let mut at = core::ptr::addr_of_mut!(__bss_start);
    let end = core::ptr::addr_of_mut!(__bss_end);
    while at < end {
        core::ptr::write_volatile(at, 0);
        at = at.add(1);
    }
    reg::write(AIRCR, CLEAR_ACTIVE);
}
