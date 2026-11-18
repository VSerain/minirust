//! Remplace le firmware qui tourne par un autre, reçu en RAM, sans rien écrire en flash.
//!
//! Le nouveau code et ses données attendent dans une zone libre (la RAM du cœur 1, arrêté).
//! Un petit bout de code indépendant de sa place, recopié tout en haut de la SRAM, les met à
//! leurs adresses (code à `0x03050000`, données à `0x03004000`), reprend la pile et le point
//! d'entrée des deux premiers mots des données, comme la boot ROM, et y saute. Le nouveau
//! firmware reprend alors la main comme au démarrage (`startup::take_over`).
//!
//! Éteindre puis rallumer le lecteur ramène le firmware flashé.
use core::arch::{asm, global_asm};

/// Recopié ici avant de servir : loin du code, des données, de la pile et de la pochette.
const TRAMPOLINE: u32 = 0x0309_F000;
const TRAMPOLINE_BYTES: usize = 0x100;

// r0 : zone d'attente, r1 : octets de code, r2 : octets de données (multiples de 4).
// Adresses en dur : 0x03050000 (code) et 0x03004000 (données), voir `firmware/link.x`.
global_asm!(
    ".section .text.echo_reload,\"ax\"",
    ".global echo_reload_start",
    ".global echo_reload_end",
    ".thumb_func",
    "echo_reload_start:",
    "movw r3, #0x0000",
    "movt r3, #0x0305",
    "1:",
    "cbz r1, 2f",
    "ldr r4, [r0], #4",
    "str r4, [r3], #4",
    "subs r1, r1, #4",
    "b 1b",
    "2:",
    "movw r3, #0x4000",
    "movt r3, #0x0300",
    "3:",
    "cbz r2, 4f",
    "ldr r4, [r0], #4",
    "str r4, [r3], #4",
    "subs r2, r2, #4",
    "b 3b",
    "4:",
    "movw r3, #0x4000",
    "movt r3, #0x0300",
    "ldr r4, [r3]",
    "ldr r5, [r3, #4]",
    "dsb",
    "isb",
    "msr msp, r4",
    "bx r5",
    "echo_reload_end:",
);

extern "C" {
    static echo_reload_start: u8;
    static echo_reload_end: u8;
}

/// Saute dans le firmware rangé à `staging` : `code_bytes` de code puis `data_bytes` de
/// données, multiples de 4.
///
/// # Safety
/// Tout ce qui tourne s'arrête : interruptions coupées, rien ne revient d'ici. Le cœur 1
/// doit être arrêté si la zone d'attente est sa RAM, et l'image doit être complète et juste.
pub unsafe fn jump(staging: u32, code_bytes: u32, data_bytes: u32) -> ! {
    asm!("cpsid i");
    let start = core::ptr::addr_of!(echo_reload_start) as usize & !1;
    let end = core::ptr::addr_of!(echo_reload_end) as usize;
    let length = (end - start).min(TRAMPOLINE_BYTES);
    core::ptr::copy_nonoverlapping(start as *const u8, TRAMPOLINE as *mut u8, length);
    asm!("dsb", "isb");
    let entry: extern "C" fn(u32, u32, u32) -> ! = core::mem::transmute((TRAMPOLINE | 1) as usize);
    entry(staging, code_bytes, data_bytes)
}

/// CRC-32 (celui de zlib), pour vérifier ce qui est arrivé.
pub fn crc32(bytes: &[u8], mut crc: u32) -> u32 {
    crc = !crc;
    for b in bytes {
        crc ^= *b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { crc >> 1 ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}
