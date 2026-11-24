//! Étapes nommées, pour savoir où le vrai lecteur se fige (version `etapes` seulement).
//!
//! Le moteur annonce une étape juste avant de l'exécuter ; l'interface, si elle l'a demandé,
//! l'envoie sur le port série USB. Un lecteur figé laisse ainsi sa dernière étape au PC. Sans
//! la fonction `etapes`, rien n'est enregistré et `step` ne fait rien.
static mut SHOW: Option<fn(&'static str)> = None;
static mut SHOW_VALUES: Option<fn(&'static str, &[u32])> = None;
static mut SHOW_STATUS: Option<fn(&'static str, &[u32])> = None;

/// Choisit qui affiche les étapes, et les relevés qui les accompagnent.
pub fn show_with(show: fn(&'static str), values: fn(&'static str, &[u32]), status: fn(&'static str, &[u32])) {
    unsafe {
        core::ptr::addr_of_mut!(SHOW).write_volatile(Some(show));
        core::ptr::addr_of_mut!(SHOW_VALUES).write_volatile(Some(values));
        core::ptr::addr_of_mut!(SHOW_STATUS).write_volatile(Some(status));
    }
}

/// Un relevé qui se met à jour en continu.
pub fn status(label: &'static str, values: &[u32]) {
    if let Some(show) = unsafe { core::ptr::addr_of!(SHOW_STATUS).read_volatile() } {
        show(label, values);
    }
}

/// Vrai si les étapes s'affichent : les relevés coûteux ne se font qu'alors.
pub fn enabled() -> bool {
    unsafe { core::ptr::addr_of!(SHOW).read_volatile().is_some() }
}

/// Une étape avec des valeurs relevées, en hexadécimal.
pub fn report(label: &'static str, values: &[u32]) {
    if let Some(show) = unsafe { core::ptr::addr_of!(SHOW_VALUES).read_volatile() } {
        show(label, values);
    }
}

/// Annonce l'étape qui commence.
pub fn step(label: &'static str) {
    black_box::step(label);
    if let Some(show) = unsafe { core::ptr::addr_of!(SHOW).read_volatile() } {
        show(label);
    }
}

static mut SHOW_BYTES: Option<fn(&'static str, &[u8])> = None;

/// Choisit qui affiche les octets échangés (`bytes`).
pub fn show_bytes_with(show: fn(&'static str, &[u8])) {
    unsafe { core::ptr::addr_of_mut!(SHOW_BYTES).write_volatile(Some(show)) };
}

/// Des octets échangés avec un périphérique, par exemple les trames du module Bluetooth.
pub fn bytes(label: &'static str, bytes: &[u8]) {
    if !cfg!(feature = "etapes") || bytes.is_empty() {
        return;
    }
    if let Some(show) = unsafe { core::ptr::addr_of!(SHOW_BYTES).read_volatile() } {
        show(label, bytes);
    }
}

/// Boîte noire : ce que faisait le cœur 0 juste avant un gel complet (plus d'interruptions,
/// la console muette, les dernières étapes perdues avant d'avoir quitté l'USB). À chaque tic
/// (10 ms), le PC et le LR interrompus ; à chaque étape, son nom. Le tout en fin de RAM du
/// cœur 1, relu au démarrage suivant (`take`) : un redémarrage par le trou RST ne l'efface pas.
pub mod black_box {
    use crate::engine::codecs::core1_api::BLACK_BOX;
    use core::sync::atomic::{AtomicBool, Ordering};

    const MAGIC: u32 = u32::from_le_bytes(*b"BOIT");
    const W_MAGIC: u32 = 0;
    const W_NOW: u32 = 1;
    /// Index du prochain relevé dans l'historique des PC.
    const W_NEXT: u32 = 2;
    const W_LR: u32 = 3;
    const W_STEP_MS: u32 = 4;
    const STEP_AT: u32 = 5;
    pub const STEP_BYTES: usize = 32;
    const HISTORY_AT: u32 = STEP_AT + STEP_BYTES as u32 / 4;
    pub const HISTORY: usize = 16;

    /// Faux tant que la RAM du cœur 1 n'est pas alimentée (`start`).
    static ON: AtomicBool = AtomicBool::new(false);

    fn get(word: u32) -> u32 {
        unsafe { core::ptr::read_volatile((BLACK_BOX + 4 * word) as *const u32) }
    }

    fn set(word: u32, value: u32) {
        unsafe { core::ptr::write_volatile((BLACK_BOX + 4 * word) as *mut u32, value) }
    }

    /// Ce que la boîte contenait au démarrage.
    pub struct Record {
        pub now_ms: u32,
        pub lr: u32,
        pub step_ms: u32,
        pub step: [u8; STEP_BYTES],
        /// Du plus ancien au plus récent.
        pub pcs: [u32; HISTORY],
    }

    /// Relit la boîte laissée par le démarrage précédent, puis commence à l'écrire. La RAM du
    /// cœur 1 doit être alimentée (`core1::hold`).
    pub fn start() -> Option<Record> {
        let record = (get(W_MAGIC) == MAGIC).then(|| {
            let next = get(W_NEXT) as usize;
            let mut step = [0u8; STEP_BYTES];
            for (i, byte) in step.iter_mut().enumerate() {
                *byte = (get(STEP_AT + i as u32 / 4) >> (8 * (i % 4))) as u8;
            }
            Record {
                now_ms: get(W_NOW),
                lr: get(W_LR),
                step_ms: get(W_STEP_MS),
                step,
                pcs: core::array::from_fn(|i| get(HISTORY_AT + ((next + i) % HISTORY) as u32)),
            }
        });
        for word in 0..HISTORY_AT + HISTORY as u32 {
            set(word, 0);
        }
        set(W_MAGIC, MAGIC);
        ON.store(true, Ordering::Relaxed);
        record
    }

    /// Sous interruption, à chaque tic.
    pub fn tick(now_ms: u32, pc: u32, lr: u32) {
        if !ON.load(Ordering::Relaxed) {
            return;
        }
        let next = get(W_NEXT) as usize % HISTORY;
        set(HISTORY_AT + next as u32, pc);
        set(W_NEXT, ((next + 1) % HISTORY) as u32);
        set(W_LR, lr);
        set(W_NOW, now_ms);
    }

    pub(super) fn step(label: &str) {
        if !ON.load(Ordering::Relaxed) {
            return;
        }
        let bytes = label.as_bytes();
        for word in 0..STEP_BYTES / 4 {
            let mut value = 0u32;
            for i in 0..4 {
                value |= (*bytes.get(word * 4 + i).unwrap_or(&0) as u32) << (8 * i);
            }
            set(STEP_AT + word as u32, value);
        }
        set(W_STEP_MS, echo_sdk::clock::now_ms());
    }
}
