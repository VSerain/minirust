//! Écran de plantage : sur un vrai lecteur, sans câble série, c'est la seule façon de savoir
//! ce qui s'est passé. Il remplace l'écran par la cause, en police intégrée (aucune lecture
//! du stockage, qui est peut-être en cause), puis attend un appui long sur Marche pour
//! éteindre.
//!
//! Deux origines : une panique Rust (message et ligne du code), ou une faute du processeur
//! et une interruption inattendue, que le SDK transmet (`probe::on_crash`).
use crate::ui::components::console::{Console, Line, COLUMNS};
use minirust_sdk::display::rgb;
use minirust_sdk::keys::{self, Key};
use minirust_sdk::probe::Crash;
use minirust_sdk::{backlight, display, power};

const ALARM: u16 = rgb(255, 80, 80);
const TEXT: u16 = rgb(220, 220, 220);
const HINT: u16 = rgb(150, 150, 150);
const BACKLIGHT_LEVEL: usize = 2;
/// Tours de boucle d'un appui long sur Marche : les interruptions sont coupées, le temps
/// ne se compte plus qu'ainsi (environ 2 s à 96 MHz).
const POWER_OFF_LOOPS: u32 = 4_000_000;

/// Écran rallumé et vidé, titre écrit.
fn start(title: &str) -> Console {
    unsafe { core::arch::asm!("cpsid i") };
    display::set_dim(0);
    display::set_on(true);
    backlight::on(BACKLIGHT_LEVEL);
    let mut console = Console::new();
    console.print(&Line::new().text("PLANTAGE DU FIRMWARE : ", ALARM).text(title, ALARM));
    console
}

/// Attend un appui long sur Marche, puis coupe l'alimentation.
fn wait_power_off(console: &mut Console) -> ! {
    console.print(&Line::new());
    console.print(&Line::new().text("PHOTO, PUIS MARCHE LONG : ETEINDRE", HINT));
    // Le bouton tenu pendant le plantage ne compte pas : on attend qu'il soit relâché.
    while keys::pressed() == Some(Key::Power) {}
    loop {
        let mut held = 0;
        while keys::pressed() == Some(Key::Power) {
            held += 1;
            if held > POWER_OFF_LOOPS {
                backlight::off();
                power::off();
            }
        }
    }
}

/// Écrit du texte en passant à la ligne quand elle est pleine.
struct Writer<'a> {
    console: &'a mut Console,
    line: Line,
    used: usize,
}

impl Writer<'_> {
    fn flush(&mut self) {
        if self.used > 0 {
            let line = core::mem::replace(&mut self.line, Line::new());
            self.console.print(&line);
            self.used = 0;
        }
    }
}

impl Writer<'_> {
    fn write_str(&mut self, text: &str) {
        for c in text.chars() {
            if c == '\n' {
                self.flush();
                continue;
            }
            if self.used == COLUMNS {
                self.flush();
            }
            let mut byte = [0u8; 1];
            let ascii = if c.is_ascii() { c } else { '?' };
            let line = core::mem::replace(&mut self.line, Line::new());
            self.line = line.text(ascii.encode_utf8(&mut byte), TEXT);
            self.used += 1;
        }
    }
}

/// Panique Rust : message, fichier et ligne.
pub fn panic(info: &core::panic::PanicInfo) -> ! {
    let mut console = start("PANIQUE");
    let mut out = Writer { console: &mut console, line: Line::new(), used: 0 };
    // Fichier et ligne, sans le message : l'écrire attirait tout `core::fmt` (plusieurs Ko)
    // dans l'image, et la ligne suffit à retrouver la cause dans le code.
    if let Some(location) = info.location() {
        out.write_str(location.file());
    }
    out.flush();
    let line = info.location().map_or(0, |location| location.line());
    console.print(&Line::new().text("LIGNE ", TEXT).number(line, 1, TEXT));
    wait_power_off(&mut console)
}

/// Faute du processeur, ou interruption inattendue.
pub fn fault(crash: &Crash) -> ! {
    let title = if crash.exception < 16 { "FAUTE" } else { "INTERRUPTION" };
    let mut console = start(title);
    let line = |name: &str, value: u32| Line::new().text(name, TEXT).hex(value, 8, TEXT);
    console.print(&line("EXCEPTION ", crash.exception));
    console.print(&line("PC   ", crash.pc));
    console.print(&line("LR   ", crash.lr));
    console.print(&line("CFSR ", crash.cfsr));
    console.print(&line("HFSR ", crash.hfsr));
    console.print(&line("ADR  ", crash.address));
    wait_power_off(&mut console)
}
