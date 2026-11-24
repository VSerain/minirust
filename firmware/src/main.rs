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

use echo_sdk::{backlight, board, clock, display, interrupts, power, startup, uart};
use engine::storage::drives::Drives;
use ui::context::Context;
use ui::screens::boot::BootLog;
use ui::screens::home::{self, Tab};
use ui::screens::{drive_select, library, menu, music_settings, now_playing, system_settings};

const STACK_TOP: u32 = 0x0308_3000;
const DIAGNOSTIC_LEVEL: usize = 2;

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

/// L'état du lecteur, hors de la pile : il vit tout le temps du programme, et la pile (40 Ko)
/// débordait sur le vrai lecteur au changement de morceau quand il y était (le code de `run`
/// en prenait 25 Ko). Débordée, elle écrasait la table des interruptions, en fin de code.
static mut CONTEXT: core::mem::MaybeUninit<Context> = core::mem::MaybeUninit::uninit();

/// Démarrage : stockage, puis l'état du lecteur. À part, pour que ses variables quittent la
/// pile avant la boucle des écrans.
#[inline(never)]
fn boot() -> &'static mut Context {
    // Chaque étape s'écrit à l'écran dès qu'elle est finie, sans rien attendre.
    let mut log = BootLog::start();
    let mut drives = Drives::open();
    log.storage(&mut drives);
    let ctx = unsafe { (*core::ptr::addr_of_mut!(CONTEXT)).write(Context::new(drives)) };
    log.ready(ctx);
    ctx
}

fn run() -> ! {
    interrupts::start();
    clock::start();
    // Allumé avant l'écran : sur un vrai lecteur, une lueur sans image montre que le firmware
    // tourne et que le souci vient de l'écran.
    backlight::on(DIAGNOSTIC_LEVEL);
    display::init();
    // Dès que l'écran marche, une faute s'y affiche au lieu de figer le lecteur.
    echo_sdk::probe::on_crash(ui::screens::crash::fault);
    // Version de diagnostic : chaque étape du lancement d'un morceau s'écrit en bas.
    #[cfg(feature = "etapes")]
    engine::trace::show_with(ui::components::step_line::draw, ui::components::step_line::draw_values, ui::components::step_line::draw_status);
    // Boîte noire suspendue : allumer la RAM du cœur 1 dès le démarrage a empêché le vrai
    // lecteur de démarrer (24/11/2026).
    // #[cfg(feature = "etapes")]
    // ui::console::start_black_box();
    #[cfg(feature = "etapes")]
    ui::console::paint_stack();
    #[cfg(feature = "etapes")]
    clock::watch_ticks(ui::console::watch_stuck_loop);
    #[cfg(feature = "etapes")]
    engine::trace::show_bytes_with(ui::components::step_line::draw_bytes);
    uart::write_str("echo-firmware: demarrage\n");

    let ctx = boot();
    let mut tab = Tab::Music;
    loop {
        // Retour maintenu : l'accueil revient sur l'onglet Musique, relevé sur l'origine.
        if ctx.take_go_home() {
            tab = Tab::Music;
        }
        tab = home::run(ctx, tab);
        // En revenant de l'explorateur, de la médiathèque ou de la lecture, l'accueil
        // montre l'onglet Musique ; les réglages, eux, retrouvent leur onglet. Relevé sur
        // le firmware d'origine.
        tab = match tab {
            Tab::Files => {
                drive_select::run(ctx);
                Tab::Music
            }
            Tab::Library => {
                library::run(ctx);
                Tab::Music
            }
            Tab::Music => {
                now_playing::run(ctx);
                Tab::Music
            }
            Tab::MusicSettings | Tab::System => {
                let items = if tab == Tab::System { system_settings::ITEMS } else { music_settings::ITEMS };
                menu::run(ctx, tab.title(), items);
                tab
            }
        };
    }
}

/// Première fonction exécutée par le firmware.
#[no_mangle]
unsafe extern "C" fn start() -> ! {
    // Le chargeur laisse interruptions, SysTick et BSS dans leur état : on reprend la main.
    startup::take_over();
    power::hold();
    board::init();
    run()
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    uart::write_str("echo-firmware: panic\n");
    ui::screens::crash::panic(info)
}
