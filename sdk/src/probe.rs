//! Accès « sondes » : lire ou écrire une adresse qui n'existe peut-être pas.
//!
//! Sur un Cortex-M3, toucher une adresse que rien ne décode lève une faute de bus, et le
//! gestionnaire de faute du SDK boucle pour toujours : le lecteur resterait figé. Ces deux
//! fonctions passent par une instruction connue ; si elle provoque une faute, le
//! gestionnaire le note, saute l'instruction et rend la main. Toute autre faute garde
//! l'ancien comportement.
//!
//! Une écriture ne provoque pas sa faute tout de suite quand le processeur la met en
//! tampon : `precise_faults` coupe ce tampon, pour que la faute tombe sur l'instruction.
use crate::reg;
use core::arch::global_asm;

/// Registre de contrôle auxiliaire du Cortex-M3 ; le bit 1 coupe le tampon d'écriture.
const ACTLR: u32 = 0xE000_E008;
const DISABLE_WRITE_BUFFER: u32 = 1 << 1;
/// État des fautes : chaque bit s'efface en y écrivant 1.
const CFSR: u32 = 0xE000_ED28;
const HFSR: u32 = 0xE000_ED2C;
/// Mots empilés à l'entrée d'une exception : r0, r1, r2, r3, r12, lr, pc, xpsr.
const STACKED_R0: usize = 0;
const STACKED_R1: usize = 1;
const STACKED_R2: usize = 2;
const STACKED_PC: usize = 6;
/// `ldr r0, [r0]` et `str r1, [r0]` tiennent sur 16 bits.
const PROBE_INSTRUCTION_BYTES: u32 = 2;

// La lecture rend sa valeur dans r0 et 1 dans r1 si elle a fauté. L'écriture rend 1 si
// elle a fauté. Les étiquettes `*_load` et `*_store` marquent l'instruction risquée.
global_asm!(
    ".section .text.echo_probe,\"ax\",%progbits",
    ".global echo_probe_read",
    ".thumb_func",
    "echo_probe_read:",
    "movs r1, #0",
    ".global echo_probe_load",
    "echo_probe_load:",
    "ldr r0, [r0]",
    "bx lr",
    ".global echo_probe_write",
    ".thumb_func",
    "echo_probe_write:",
    "movs r2, #0",
    ".global echo_probe_store",
    "echo_probe_store:",
    "str r1, [r0]",
    "dsb",
    "mov r0, r2",
    "bx lr",
    // Entrée du gestionnaire de faute : retrouve la pile où le processeur a rangé les
    // registres, puis passe la main à `on_fault`.
    ".global echo_fault_entry",
    ".thumb_func",
    "echo_fault_entry:",
    "tst lr, #4",
    "ite eq",
    "mrseq r0, msp",
    "mrsne r0, psp",
    "b echo_on_fault",
);

extern "C" {
    fn echo_probe_read(address: u32) -> u64;
    fn echo_probe_write(address: u32, value: u32) -> u32;
    static echo_probe_load: u8;
    static echo_probe_store: u8;
    pub(crate) fn echo_fault_entry();
}

/// Ce que le processeur dit d'une faute qui n'est pas une sonde.
#[derive(Clone, Copy)]
pub struct Crash {
    /// Instruction fautive, et adresse de retour de la fonction en cours.
    pub pc: u32,
    pub lr: u32,
    /// Causes : `CFSR` (accès, instruction, usage), `HFSR`, et l'adresse fautive si connue.
    pub cfsr: u32,
    pub hfsr: u32,
    pub address: u32,
    /// Numéro d'exception (`IPSR`) : 3 pour une faute, 16 et plus pour une interruption
    /// que personne n'a demandée.
    pub exception: u32,
}

const BFAR: u32 = 0xE000_ED38;
const MMFAR: u32 = 0xE000_ED34;
const BFAR_VALID: u32 = 1 << 15;
const MMFAR_VALID: u32 = 1 << 7;
const STACKED_LR: usize = 5;

/// Fonction appelée sur une faute ou une interruption inattendue : le firmware y affiche la
/// cause, sinon le lecteur reste figé sans rien dire. Elle ne revient pas.
static mut ON_CRASH: Option<fn(&Crash) -> !> = None;

/// Choisit la fonction appelée en cas de plantage.
pub fn on_crash(report: fn(&Crash) -> !) {
    unsafe { core::ptr::addr_of_mut!(ON_CRASH).write_volatile(Some(report)) };
}

/// Rapporte un plantage : jamais de retour.
pub(crate) fn crash(pc: u32, lr: u32) -> ! {
    let cfsr = reg::read(CFSR);
    let address = if cfsr & BFAR_VALID != 0 {
        reg::read(BFAR)
    } else if cfsr & MMFAR_VALID != 0 {
        reg::read(MMFAR)
    } else {
        0
    };
    let exception: u32;
    unsafe { core::arch::asm!("mrs {}, ipsr", out(reg) exception) };
    let crash = Crash { pc, lr, cfsr, hfsr: reg::read(HFSR), address, exception: exception & 0x1FF };
    if let Some(report) = unsafe { core::ptr::addr_of!(ON_CRASH).read_volatile() } {
        report(&crash);
    }
    loop {}
}

/// Faute pendant une sonde : on la saute ; sinon, le firmware affiche ce qui s'est passé.
#[no_mangle]
unsafe extern "C" fn echo_on_fault(frame: *mut u32) {
    let pc = frame.add(STACKED_PC).read_volatile();
    if pc == core::ptr::addr_of!(echo_probe_load) as u32 {
        frame.add(STACKED_R0).write_volatile(0);
        frame.add(STACKED_R1).write_volatile(1);
    } else if pc == core::ptr::addr_of!(echo_probe_store) as u32 {
        frame.add(STACKED_R2).write_volatile(1);
    } else {
        crash(pc, frame.add(STACKED_LR).read_volatile());
    }
    frame.add(STACKED_PC).write_volatile(pc + PROBE_INSTRUCTION_BYTES);
    reg::write(CFSR, reg::read(CFSR));
    reg::write(HFSR, reg::read(HFSR));
}

/// Rend les fautes d'écriture immédiates. Plus lent : à réserver aux tests.
pub fn precise_faults() {
    reg::modify(ACTLR, |value| value | DISABLE_WRITE_BUFFER);
}

/// Lit un mot, ou `None` si l'adresse n'existe pas.
pub fn read(address: u32) -> Option<u32> {
    let result = unsafe { echo_probe_read(address) };
    let faulted = (result >> 32) as u32 != 0;
    (!faulted).then_some(result as u32)
}

/// Écrit un mot. Faux si l'adresse n'existe pas.
pub fn write(address: u32, value: u32) -> bool {
    unsafe { echo_probe_write(address, value) == 0 }
}
