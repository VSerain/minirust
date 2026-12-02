//! Firmware de diagnostic de l'Echo Mini : il dit ce que le vrai lecteur a dans le ventre.
//!
//! Il affiche le modèle du processeur, sa fréquence mesurée, et la taille de chaque zone de
//! RAM. Volontairement minimal : écran, boutons et alimentation, rien sur le stockage. C'est
//! aussi un premier essai prudent sur un vrai lecteur : s'il s'affiche, la mise en route de
//! la carte et l'écran fonctionnent.
//!
//! Organisation, comme le firmware principal :
//! - `probes` : les mesures, sans dessin ;
//! - `screen` : l'affichage, sans mesure.
//! Tout accès matériel passe par le SDK (`minirust_sdk`).
#![no_std]
#![no_main]

#[cfg(feature = "etapes")]
mod marks;
mod probes;
mod screen;

use minirust_sdk::keys::{self, Key};
use minirust_sdk::{backlight, board, clock, display, interrupts, power, startup, uart};
use screen::report;

const STACK_TOP: u32 = 0x0307_A000;
const BACKLIGHT_LEVEL: usize = 2;
/// Appui sur le bouton marche qui éteint le lecteur.
const POWER_OFF_MS: u32 = 2000;

#[repr(C)]
struct EntryVector(u32, unsafe extern "C" fn() -> !);
unsafe impl Sync for EntryVector {}

/// La boot ROM lit ces deux mots en premier : pile initiale et point d'entrée.
#[used]
#[link_section = ".entry"]
static ENTRY: EntryVector = EntryVector(STACK_TOP, start);

/// La même paire au tout début du code, à 0x03050000. L'origine en a une aussi à cet
/// endroit : on ne sait pas laquelle des deux la vraie boot ROM lit (l'émulateur prend celle
/// des données), donc on fournit les deux.
#[used]
#[link_section = ".vectors"]
static CODE_ENTRY: EntryVector = EntryVector(STACK_TOP, start);

/// Attend que le bouton marche, tenu pour allumer, soit relâché ; puis l'éteint sur un
/// appui long.
fn wait_power_off() -> ! {
    while keys::pressed() == Some(Key::Power) {
        clock::delay_ms(10);
    }
    loop {
        let start = clock::now_ms();
        while keys::pressed() == Some(Key::Power) {
            if clock::now_ms().wrapping_sub(start) >= POWER_OFF_MS {
                backlight::off();
                power::off();
            }
        }
        interrupts::sleep();
    }
}

fn run() -> ! {
    interrupts::start();
    clock::start();
    // Allumé avant l'écran : une lueur sans image montrerait que seul l'écran pose problème.
    backlight::on(BACKLIGHT_LEVEL);
    display::init();
    uart::write_str("minirust-diag: demarrage\n");
    report::draw_title();

    let cpu = probes::cpu::measure();
    report::draw_cpu(&cpu);
    report::draw_progress("TEST DE LA RAM...");
    let zones = probes::ram::measure();
    report::draw_ram(&zones);
    report::draw_help();
    uart::write_str("minirust-diag: fini\n");
    wait_power_off()
}

/// Première fonction exécutée par le firmware.
#[no_mangle]
unsafe extern "C" fn start() -> ! {
    // Le chargeur laisse interruptions, SysTick et BSS dans leur état : on reprend la main.
    startup::take_over();
    power::hold();
    // Avant `board::init`, le cœur tourne encore aux 24 MHz laissés par la boot ROM.
    #[cfg(feature = "etapes")]
    {
        marks::open_clocks();
        marks::reached(1, 24);
        // Repères 2 à 8 à l'intérieur de la mise en route de la carte.
        board::init_marked(marks::reached);
    }
    #[cfg(not(feature = "etapes"))]
    board::init();
    run()
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    uart::write_str("minirust-diag: panic\n");
    loop {}
}
