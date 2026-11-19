//! Anneau d'échantillons entre la source et la sortie audio.
//!
//! Les échantillons sont au format attendu par la sortie : un mot de 32 bits par
//! voie, le son dans les bits de poids fort.

use core::sync::atomic::{compiler_fence, AtomicUsize, Ordering};

const CAPACITY: usize = 32768;

static mut SAMPLES: [u32; CAPACITY] = [0; CAPACITY];

/// Taille de l'anneau, pour qui l'emprunte.
#[allow(dead_code)]
pub const CAPACITY_BYTES: usize = CAPACITY * 4;

/// Mémoire de l'anneau, pour un travail de fond pendant que rien ne joue.
pub fn scratch() -> *mut u8 {
    unsafe { core::ptr::addr_of_mut!(SAMPLES) as *mut u8 }
}

fn samples() -> &'static mut [u32; CAPACITY] {
    unsafe { &mut *core::ptr::addr_of_mut!(SAMPLES) }
}

/// Les compteurs ne font qu'augmenter : leur différence donne le remplissage. Le premier
/// avance sous interruption (`feeder`), le second dans la boucle principale.
static READ: AtomicUsize = AtomicUsize::new(0);
static WRITE: AtomicUsize = AtomicUsize::new(0);

fn read() -> usize {
    READ.load(Ordering::Relaxed)
}

fn write() -> usize {
    WRITE.load(Ordering::Relaxed)
}

/// L'anneau est unique : ce type n'en est que la poignée.
#[derive(Default)]
pub struct Ring;

impl Ring {
    /// Échantillons prêts à sortir.
    pub fn len(&self) -> usize {
        write().wrapping_sub(read())
    }

    pub fn free(&self) -> usize {
        CAPACITY - self.len()
    }

    /// Échantillons que l'anneau peut tenir.
    pub fn capacity(&self) -> usize {
        CAPACITY
    }

    /// À n'appeler que s'il reste de la place, voir `free`.
    #[inline]
    pub fn push(&mut self, sample: u32) {
        let position = write();
        samples()[position % CAPACITY] = sample;
        // L'interruption ne doit voir le nouveau compteur qu'une fois l'échantillon écrit.
        compiler_fence(Ordering::Release);
        WRITE.store(position.wrapping_add(1), Ordering::Relaxed);
    }

    /// Place libre contiguë à l'écriture, à remplir puis à valider par `commit`. Remplir un
    /// bloc puis avancer le compteur une fois coûte bien moins sur le vrai lecteur qu'un
    /// `push` (compteur et barrière) par échantillon.
    pub fn spare(&mut self) -> &'static mut [u32] {
        let start = write() % CAPACITY;
        let count = self.free().min(CAPACITY - start);
        &mut samples()[start..start + count]
    }

    /// Valide `count` échantillons écrits dans `spare`.
    pub fn commit(&mut self, count: usize) {
        // L'interruption ne doit voir le nouveau compteur qu'une fois les échantillons écrits.
        compiler_fence(Ordering::Release);
        WRITE.store(write().wrapping_add(count), Ordering::Relaxed);
    }

    /// Plus longue suite d'échantillons sans repasser par le début, limitée à `limit`.
    pub fn contiguous(&self, limit: usize) -> &'static [u32] {
        let start = read() % CAPACITY;
        let count = self.len().min(CAPACITY - start).min(limit);
        &samples()[start..start + count]
    }

    /// Abandonne tout ce qui n'a pas encore été joué.
    pub fn clear(&mut self) {
        READ.store(write(), Ordering::Relaxed);
    }

    /// Libère `count` échantillons déjà joués.
    pub fn release(&mut self, count: usize) {
        READ.store(read().wrapping_add(count), Ordering::Relaxed);
    }
}
