//! Anneau d'échantillons entre la source et la sortie audio.
//!
//! Les échantillons sont au format attendu par la sortie : un mot de 32 bits par
//! voie, le son dans les bits de poids fort.
//!
//! Deux emplacements possibles. Pour notre programme du cœur 1, l'anneau est celui de la
//! mémoire partagée (`core1_api`) : le cœur 1 l'écrit, le DMA de la sortie le lit directement,
//! et le cœur 0 n'a plus rien à recopier. Sinon (décodeurs d'origine, WAV du cœur 0), il est
//! dans la SRAM du cœur 0. Les compteurs ne font qu'augmenter, leur différence donne le
//! remplissage ; les deux tailles sont des puissances de deux, et l'index reste juste quand ils
//! repassent par zéro.

use crate::engine::codecs::core1_api as api;
use core::sync::atomic::{compiler_fence, AtomicBool, AtomicUsize, Ordering};

const CAPACITY: usize = 32768;
const _: () = assert!(CAPACITY.is_power_of_two());

static mut SAMPLES: [u32; CAPACITY] = [0; CAPACITY];

/// Taille de l'anneau du cœur 0, pour qui l'emprunte.
#[allow(dead_code)]
pub const CAPACITY_BYTES: usize = CAPACITY * 4;

/// Mémoire de l'anneau du cœur 0, pour un travail de fond pendant que rien ne joue.
pub fn scratch() -> *mut u8 {
    unsafe { core::ptr::addr_of_mut!(SAMPLES) as *mut u8 }
}

/// Vrai : l'anneau est celui du cœur 1.
static IN_CORE1: AtomicBool = AtomicBool::new(false);

/// Choisit l'anneau ; à n'appeler que sortie arrêtée (`feeder::reset`).
pub fn use_core1(on: bool) {
    IN_CORE1.store(on, Ordering::Relaxed);
}

fn in_core1() -> bool {
    IN_CORE1.load(Ordering::Relaxed)
}

fn capacity() -> usize {
    if in_core1() { api::PCM_WORDS as usize } else { CAPACITY }
}

fn samples() -> &'static mut [u32] {
    if in_core1() {
        unsafe { core::slice::from_raw_parts_mut(api::PCM_BASE as *mut u32, api::PCM_WORDS as usize) }
    } else {
        unsafe { &mut *core::ptr::addr_of_mut!(SAMPLES) }
    }
}

/// Avancé sous interruption (`feeder`), au fil du son joué.
static READ: AtomicUsize = AtomicUsize::new(0);
/// Avancé dans la boucle principale (ou par le cœur 1).
static WRITE: AtomicUsize = AtomicUsize::new(0);

fn read() -> usize {
    if in_core1() { api::get(api::W_PCM_READ) as usize } else { READ.load(Ordering::Relaxed) }
}

fn write() -> usize {
    if in_core1() { api::get(api::W_PCM_WRITE) as usize } else { WRITE.load(Ordering::Relaxed) }
}

fn set_read(value: usize) {
    if in_core1() {
        api::set(api::W_PCM_READ, value as u32);
    } else {
        READ.store(value, Ordering::Relaxed);
    }
}

/// L'anneau du cœur 1 n'est écrit que par le cœur 1.
fn set_write(value: usize) {
    if !in_core1() {
        WRITE.store(value, Ordering::Relaxed);
    }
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
        capacity() - self.len()
    }

    /// Échantillons que l'anneau peut tenir.
    pub fn capacity(&self) -> usize {
        capacity()
    }

    /// À n'appeler que s'il reste de la place, voir `free`.
    #[inline]
    pub fn push(&mut self, sample: u32) {
        let position = write();
        samples()[position % capacity()] = sample;
        // L'interruption ne doit voir le nouveau compteur qu'une fois l'échantillon écrit.
        compiler_fence(Ordering::Release);
        set_write(position.wrapping_add(1));
    }

    /// Place libre contiguë à l'écriture, à remplir puis à valider par `commit`. Remplir un
    /// bloc puis avancer le compteur une fois coûte bien moins sur le vrai lecteur qu'un
    /// `push` (compteur et barrière) par échantillon.
    pub fn spare(&mut self) -> &'static mut [u32] {
        let start = write() % capacity();
        let count = self.free().min(capacity() - start);
        &mut samples()[start..start + count]
    }

    /// Valide `count` échantillons écrits dans `spare`.
    pub fn commit(&mut self, count: usize) {
        // L'interruption ne doit voir le nouveau compteur qu'une fois les échantillons écrits.
        compiler_fence(Ordering::Release);
        set_write(write().wrapping_add(count));
    }

    /// Plus longue suite d'échantillons sans repasser par le début, limitée à `limit`.
    pub fn contiguous(&self, limit: usize) -> &'static [u32] {
        let start = read() % capacity();
        let count = self.len().min(capacity() - start).min(limit);
        // Ce que le cœur 1 a écrit avant d'avancer son compteur doit être relu après lui.
        api::fence();
        &samples()[start..start + count]
    }

    /// Abandonne tout ce qui n'a pas encore été joué.
    pub fn clear(&mut self) {
        set_read(write());
        if in_core1() {
            crate::engine::codecs::ours::wake();
        }
    }

    /// Libère `count` échantillons déjà joués.
    pub fn release(&mut self, count: usize) {
        set_read(read().wrapping_add(count));
        if in_core1() {
            crate::engine::codecs::ours::wake_for_space(self.free() as u32);
        }
    }
}
