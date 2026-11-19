//! Interruptions du cœur 0, et sommeil du processeur.
//!
//! Trois sources seulement :
//! - SysTick, toutes les 10 ms, compte le temps (`clock`) ;
//! - le DMA audio enchaîne les blocs de son (`audio`), quoi que fasse le reste du firmware ;
//! - la mailbox ne sert qu'à réveiller le cœur 0 quand le décodeur lui parle.
//!
//! `sleep` arrête le processeur jusqu'au prochain de ces événements. Un cœur qui attend en
//! bouclant consomme du courant sur un vrai lecteur, et du temps de calcul dans l'émulateur.
use crate::{audio, clock, probe, reg};
use core::arch::asm;

const VTOR: u32 = 0xE000_ED08;
const NVIC_ENABLE: u32 = 0xE000_E100;
const NVIC_DISABLE: u32 = 0xE000_E180;

const SYSTEM_VECTORS: usize = 16;
const VECTORS: usize = SYSTEM_VECTORS + 32;
const VECTOR_HARD_FAULT: usize = 3;
const VECTOR_SYSTICK: usize = 15;

pub(crate) const IRQ_DMA: u32 = 6;
const IRQ_MAILBOX: u32 = 9;
/// Seuls les canaux décodage (1) et fichier (2) réveillent : le canal 0 porte des messages
/// que personne ne relève pendant la lecture, ils empêcheraient de dormir.
const WAKE_MAILBOX: u32 = 0b110 << IRQ_MAILBOX;

type Handler = unsafe extern "C" fn();

/// Le processeur exige une table alignée sur sa taille, arrondie à la puissance de deux.
#[repr(C, align(256))]
struct Table([Handler; VECTORS]);

const fn table() -> Table {
    let mut vectors: [Handler; VECTORS] = [unexpected; VECTORS];
    // Saute les fautes des sondes de `probe` ; les autres bouclent, comme `unexpected`.
    vectors[VECTOR_HARD_FAULT] = probe::echo_fault_entry;
    vectors[VECTOR_SYSTICK] = clock::echo_tick_entry;
    vectors[SYSTEM_VECTORS + IRQ_DMA as usize] = audio::on_dma;
    let mut channel = 0;
    while channel < 4 {
        vectors[SYSTEM_VECTORS + IRQ_MAILBOX as usize + channel] = on_mailbox;
        channel += 1;
    }
    Table(vectors)
}

static TABLE: Table = table();

/// Une interruption que personne n'a demandée, ou une faute : on s'arrête là.
unsafe extern "C" fn unexpected() {
    // Pas de pile d'exception à lire ici : le numéro d'exception suffit à la reconnaître.
    probe::crash(0, 0)
}

/// Interruptions reçues depuis le démarrage, pour les relevés de diagnostic : DMA audio et
/// mailbox. Un compte qui n'avance pas dit qu'une source ne réveille pas le cœur 0.
pub static DMA_COUNT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
pub static MAILBOX_COUNT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// Interruptions DMA et mailbox reçues depuis le démarrage.
pub fn counts() -> (u32, u32) {
    use core::sync::atomic::Ordering::Relaxed;
    (DMA_COUNT.load(Relaxed), MAILBOX_COUNT.load(Relaxed))
}

/// Le réveil a eu lieu : le message reste à lire, la ligne resterait donc active.
unsafe extern "C" fn on_mailbox() {
    MAILBOX_COUNT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    reg::write(NVIC_DISABLE, WAKE_MAILBOX);
}

/// Installe la table et autorise les interruptions. À appeler avant tout le reste.
pub fn start() {
    reg::write(VTOR, core::ptr::addr_of!(TABLE) as u32);
    unsafe { asm!("cpsie i") };
}

/// Autorise une interruption matérielle.
pub(crate) fn enable(irq: u32) {
    reg::write(NVIC_ENABLE, 1 << irq);
}

/// Exécute `work` sans qu'une interruption puisse s'intercaler.
pub fn critical<R>(work: impl FnOnce() -> R) -> R {
    unsafe { asm!("cpsid i") };
    let result = work();
    unsafe { asm!("cpsie i") };
    result
}

/// Dort jusqu'au prochain événement : au plus 10 ms, la période de SysTick.
pub fn sleep() {
    // Masquées pendant l'armement : un message arrivé juste avant réveille tout de suite.
    unsafe {
        asm!("cpsid i");
        reg::write(NVIC_ENABLE, WAKE_MAILBOX);
        asm!("wfi", "cpsie i");
    }
}
