//! Événements publiés par le moteur, que l'interface reçoit au lieu d'interroger le lecteur
//! à chaque tour (`ui::navigator` les transmet à l'écran affiché).
//!
//! Une file courte : un écran qui ne s'en sert pas les laisse passer. Celui qui en ouvre un
//! autre se recale sur l'état du lecteur au retour, puisque c'est l'autre qui les a reçus.
use core::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// Un nouveau morceau a démarré.
    TrackChanged,
    /// La lecture s'est arrêtée.
    Stopped,
    /// La pochette du morceau est décodée.
    CoverReady,
    /// Pause ou reprise.
    PauseChanged,
}

const CAPACITY: usize = 8;
static mut QUEUE: [Option<Notice>; CAPACITY] = [None; CAPACITY];
/// Prochain à lire et prochain à écrire : leur différence est le nombre en attente.
static READ: AtomicUsize = AtomicUsize::new(0);
static WRITE: AtomicUsize = AtomicUsize::new(0);

/// Publie `notice`. File pleine, le plus ancien est perdu.
pub fn post(notice: Notice) {
    let write = WRITE.load(Ordering::Relaxed);
    unsafe { (*core::ptr::addr_of_mut!(QUEUE))[write % CAPACITY] = Some(notice) };
    WRITE.store(write.wrapping_add(1), Ordering::Relaxed);
    if write.wrapping_sub(READ.load(Ordering::Relaxed)) >= CAPACITY {
        READ.store(write.wrapping_add(1).wrapping_sub(CAPACITY), Ordering::Relaxed);
    }
}

/// Le plus ancien événement en attente.
pub fn take() -> Option<Notice> {
    let read = READ.load(Ordering::Relaxed);
    if read == WRITE.load(Ordering::Relaxed) {
        return None;
    }
    READ.store(read.wrapping_add(1), Ordering::Relaxed);
    unsafe { (*core::ptr::addr_of!(QUEUE))[read % CAPACITY] }
}
