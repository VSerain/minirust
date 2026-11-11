//! Firmware libre de l'Echo Mini.
//!
//! Il ne touche jamais aux registres : tout passe par le SDK (`echo_sdk`).
//!
//! Organisation :
//! - `resources` : d'où viennent images, police et textes ;
//! - `engine` : le fonctionnement interne, sans dessin ;
//! - `ui` : composants visuels et écrans.
//!
//! Déroulement : `start` garde le lecteur allumé, puis `run` initialise le tout et
//! enchaîne les écrans depuis l'accueil.
#![no_std]
#![no_main]

mod engine;
mod resources;
mod ui;

use echo_sdk::{backlight, board, clock, display, interrupts, power, uart};
use engine::storage::drives::Drives;
use ui::context::Context;
use ui::screens::boot::BootLog;
use ui::screens::home::{self, Tab};
use ui::screens::{drive_select, library, menu, music_settings, now_playing, system_settings};

const STACK_TOP: u32 = 0x0307_A000;
const DIAGNOSTIC_LEVEL: usize = 2;

#[repr(C)]
struct EntryVector(u32, unsafe extern "C" fn() -> !);
unsafe impl Sync for EntryVector {}

/// La boot ROM lit ces deux mots en premier : pile initiale et point d'entrée.
#[used]
#[link_section = ".entry"]
static ENTRY: EntryVector = EntryVector(STACK_TOP, start);

fn run() -> ! {
    interrupts::start();
    clock::start();
    // Allumé avant l'écran : sur un vrai lecteur, une lueur sans image montre que le firmware
    // tourne et que le souci vient de l'écran.
    backlight::on(DIAGNOSTIC_LEVEL);
    display::init();
    uart::write_str("echo-firmware: demarrage\n");

    // Chaque étape s'écrit à l'écran dès qu'elle est finie, sans rien attendre.
    let mut log = BootLog::start();
    let mut drives = Drives::open();
    log.storage(&mut drives);
    let mut ctx = Context::new(drives);
    log.ready(&ctx);
    let mut tab = Tab::Music;
    loop {
        // Retour maintenu : l'accueil revient sur l'onglet Musique, relevé sur l'origine.
        if ctx.take_go_home() {
            tab = Tab::Music;
        }
        tab = home::run(&mut ctx, tab);
        // En revenant de l'explorateur, de la médiathèque ou de la lecture, l'accueil
        // montre l'onglet Musique ; les réglages, eux, retrouvent leur onglet. Relevé sur
        // le firmware d'origine.
        tab = match tab {
            Tab::Files => {
                drive_select::run(&mut ctx);
                Tab::Music
            }
            Tab::Library => {
                library::run(&mut ctx);
                Tab::Music
            }
            Tab::Music => {
                now_playing::run(&mut ctx);
                Tab::Music
            }
            Tab::MusicSettings | Tab::System => {
                let items = if tab == Tab::System { system_settings::ITEMS } else { music_settings::ITEMS };
                menu::run(&mut ctx, tab.title(), items);
                tab
            }
        };
    }
}

/// Première fonction exécutée par le firmware.
#[no_mangle]
unsafe extern "C" fn start() -> ! {
    power::hold();
    board::init();
    run()
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    uart::write_str("echo-firmware: panic\n");
    loop {}
}
