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
