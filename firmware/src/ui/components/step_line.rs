//! Journal des étapes, en bas de l'écran (version `etapes`, voir `engine::trace`).
//!
//! Les `LINES` dernières actions du moteur restent affichées, la plus récente marquée de `>`.
//! Un lecteur figé montre ainsi ce qui précédait le blocage. Chaque action réécrit une seule
//! ligne, à tour de rôle : redessiner tout le bloc ralentirait trop les longs travaux
//! (médiathèque). Le journal se dessine par-dessus l'écran en cours.
use crate::resources::console_font::{draw_char, ADVANCE, LINE_HEIGHT};
use core::sync::atomic::{AtomicUsize, Ordering};
use echo_sdk::display::{rgb, HEIGHT, WIDTH};
use echo_sdk::{interrupts, keys};

const INK: u16 = rgb(255, 220, 60);
const OLD_INK: u16 = rgb(160, 140, 40);
const PAPER: u16 = rgb(0, 0, 0);
const COLUMNS: usize = (WIDTH / ADVANCE) as usize;
const LINES: usize = 8;
const TOP: u16 = HEIGHT - LINES as u16 * LINE_HEIGHT;

/// Nombre d'actions écrites depuis le démarrage : la suivante va à la ligne `NEXT % LINES`.
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn row_y(row: usize) -> u16 {
    TOP + row as u16 * LINE_HEIGHT
}

/// Écrit `text` sur la ligne suivante du journal, et éteint la marque de la précédente.
fn log(text: &[u8; COLUMNS]) {
    let index = NEXT.fetch_add(1, Ordering::Relaxed);
    let row = index % LINES;
    if index > 0 {
        let previous = (index - 1) % LINES;
        draw_char(b' ', 0, row_y(previous), OLD_INK, PAPER);
    }
    for (column, c) in text.iter().enumerate() {
        draw_char(*c, column as u16 * ADVANCE, row_y(row), INK, PAPER);
    }
}

/// `> ` puis le libellé, puis les valeurs en décimal, tronqué à la largeur de l'écran.
fn line(label: &str, values: &[u32]) -> [u8; COLUMNS] {
    let mut text = [b' '; COLUMNS];
    text[0] = b'>';
    let mut at = 2;
    for &b in label.as_bytes() {
        if at < COLUMNS {
            text[at] = b;
            at += 1;
        }
    }
    for &value in values {
        let mut digits = [0u8; 10];
        let mut n = value;
        let mut used = 0;
        loop {
            digits[used] = b'0' + (n % 10) as u8;
            used += 1;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        if at + 1 + used > COLUMNS {
            break;
        }
        at += 1;
        for i in (0..used).rev() {
            text[at] = digits[i];
            at += 1;
        }
    }
    text
}

/// Une étape qui commence.
pub fn draw(label: &'static str) {
    log(&line(label, &[]));
}

/// Une étape et ses valeurs, puis attente d'une touche : un relevé se photographie.
pub fn draw_values(label: &'static str, values: &[u32]) {
    draw_status(label, values);
    // Relâchée d'abord si elle était encore tenue.
    while keys::pressed().is_some() {
        interrupts::sleep();
    }
    while keys::pressed().is_none() {
        interrupts::sleep();
    }
    while keys::pressed().is_some() {
        interrupts::sleep();
    }
}

/// Une étape et ses valeurs, sans attendre.
pub fn draw_status(label: &'static str, values: &[u32]) {
    log(&line(label, values));
}
