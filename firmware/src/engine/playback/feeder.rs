//! Envoie l'anneau vers la sortie audio, bloc après bloc, sous interruption.
//!
//! Le bloc suivant part à la fin du précédent, sans passer par la boucle principale. Le son
//! ne dépend donc pas de ce que font les écrans : tant que l'anneau n'est pas vide, un
//! dessin un peu long ne s'entend pas.
use super::ring::Ring;
use minirust_sdk::{audio, dma, interrupts};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

/// Tours d'attente de la fin du bloc en cours (un bloc dure au plus quelques dizaines de ms).
const RESET_WAIT_LIMIT: u32 = 20_000_000;

const SAMPLES_PER_FRAME: usize = 2;

/// Faux en pause : le bloc en cours finit, le suivant ne part pas.
static RUNNING: AtomicBool = AtomicBool::new(false);
/// Échantillons confiés au DMA, à libérer quand il a fini. Zéro si rien ne sort.
static PLAYING: AtomicUsize = AtomicUsize::new(0);
static PLAYED_FRAMES: AtomicU32 = AtomicU32::new(0);
/// Le moins d'échantillons restés dans l'anneau à une fin de bloc, depuis le dernier relevé.
static LOW_WATER: AtomicUsize = AtomicUsize::new(usize::MAX);

fn send_next_block() {
    let samples = Ring.contiguous(dma::MAX_BLOCK as usize);
    PLAYING.store(samples.len(), Ordering::Relaxed);
    if !samples.is_empty() {
        audio::play(samples);
    }
}

fn on_block_end() {
    let played = PLAYING.swap(0, Ordering::Relaxed);
    Ring.release(played);
    PLAYED_FRAMES.fetch_add((played / SAMPLES_PER_FRAME) as u32, Ordering::Relaxed);
    if RUNNING.load(Ordering::Relaxed) {
        LOW_WATER.fetch_min(Ring.len(), Ordering::Relaxed);
        send_next_block();
    }
}

/// Le moins d'échantillons d'avance depuis le dernier appel, s'il y a eu une fin de bloc.
pub fn take_low_water() -> Option<usize> {
    let low = LOW_WATER.swap(usize::MAX, Ordering::Relaxed);
    (low != usize::MAX).then_some(low)
}

/// À appeler une fois, avant de jouer quoi que ce soit.
pub fn start() {
    audio::on_finished(on_block_end);
}

/// Lance la sortie, ou la relance si l'anneau s'était vidé.
pub fn resume() {
    interrupts::critical(|| {
        RUNNING.store(true, Ordering::Relaxed);
        if idle() {
            send_next_block();
        }
    });
}

pub fn pause() {
    RUNNING.store(false, Ordering::Relaxed);
}

/// Vrai si rien n'est en train de sortir.
pub fn idle() -> bool {
    PLAYING.load(Ordering::Relaxed) == 0
}

pub fn played_frames() -> u32 {
    PLAYED_FRAMES.load(Ordering::Relaxed)
}

/// Attend que le bloc en cours soit fini (borné), sans toucher à l'anneau.
pub fn wait_idle() {
    for _ in 0..RESET_WAIT_LIMIT {
        if idle() {
            break;
        }
    }
}

/// Laisse finir le bloc en cours, puis repart de zéro avec un anneau vide.
pub fn reset() {
    pause();
    // Borné : sur le vrai lecteur, un DMA qui ne finit jamais figerait tout ici.
    for _ in 0..RESET_WAIT_LIMIT {
        if idle() {
            break;
        }
    }
    Ring.clear();
    PLAYED_FRAMES.store(0, Ordering::Relaxed);
}
