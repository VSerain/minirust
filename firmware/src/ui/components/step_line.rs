//! Journal des étapes sur le port série USB (version `etapes`, voir `engine::trace`).
//!
//! Chaque action du moteur part en une ligne « ms LIBELLÉ valeurs », lisible depuis le PC
//! (`/dev/ttyACM0`). Rien n'est dessiné à l'écran et rien n'attend de touche : l'interface
//! reste celle de la version normale.
use minirust_sdk::{clock, usb};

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

/// Octets par ligne de `draw_bytes`.
const BYTES_PER_LINE: usize = 24;

/// « ms LIBELLÉ 43 51 30 … |CQ0…| » : des octets échangés, en hexadécimal puis en texte.
pub fn draw_bytes(label: &'static str, bytes: &[u8]) {
    if !usb::started() {
        return;
    }
    for chunk in bytes.chunks(BYTES_PER_LINE) {
        let mut text = [0u8; 160];
        let mut at = 0;
        push_number(&mut text, &mut at, clock::now_ms());
        let mut put = |b: u8, at: &mut usize| {
            if *at < text.len() - 2 {
                text[*at] = b;
                *at += 1;
            }
        };
        put(b' ', &mut at);
        for b in label.bytes() {
            put(b, &mut at);
        }
        for b in chunk {
            put(b' ', &mut at);
            put(b"0123456789ABCDEF"[(b >> 4) as usize], &mut at);
            put(b"0123456789ABCDEF"[(b & 15) as usize], &mut at);
        }
        put(b' ', &mut at);
        put(b'|', &mut at);
        for &b in chunk {
            put(if (0x20..0x7F).contains(&b) { b } else { b'.' }, &mut at);
        }
        put(b'|', &mut at);
        text[at..at + 2].copy_from_slice(b"\r\n");
        usb::write(&text[..at + 2]);
        usb::poll();
    }
}
