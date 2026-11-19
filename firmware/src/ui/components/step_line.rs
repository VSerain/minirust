//! Journal des étapes sur le port série USB (version `etapes`, voir `engine::trace`).
//!
//! Chaque action du moteur part en une ligne « ms LIBELLÉ valeurs », lisible depuis le PC
//! (`/dev/ttyACM0`). Rien n'est dessiné à l'écran et rien n'attend de touche : l'interface
//! reste celle de la version normale.
use echo_sdk::{clock, usb};

/// Écrit un nombre en décimal à la suite de `out`.
fn push_number(out: &mut [u8], at: &mut usize, value: u32) {
    let mut digits = [0u8; 10];
    let (mut n, mut used) = (value, 0);
    loop {
        digits[used] = b'0' + (n % 10) as u8;
        used += 1;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    for i in (0..used).rev() {
        if *at < out.len() {
            out[*at] = digits[i];
            *at += 1;
        }
    }
}

/// La même ligne sur le port série USB, entière, précédée du temps en ms.
fn to_usb(label: &str, values: &[u32]) {
    if !usb::started() {
        return;
    }
    let mut text = [0u8; 160];
    let mut at = 0;
    push_number(&mut text, &mut at, clock::now_ms());
    for b in b" ".iter().chain(label.as_bytes()) {
        if at < text.len() {
            text[at] = *b;
            at += 1;
        }
    }
    for &value in values {
        if at < text.len() {
            text[at] = b' ';
            at += 1;
        }
        push_number(&mut text, &mut at, value);
    }
    let end = at.min(text.len() - 2);
    text[end..end + 2].copy_from_slice(b"\r\n");
    usb::write(&text[..end + 2]);
    usb::poll();
}

/// Une étape qui commence.
pub fn draw(label: &'static str) {
    to_usb(label, &[]);
}

/// Une étape et ses valeurs.
pub fn draw_values(label: &'static str, values: &[u32]) {
    to_usb(label, values);
}

/// Un relevé qui se met à jour en continu.
pub fn draw_status(label: &'static str, values: &[u32]) {
    to_usb(label, values);
}
