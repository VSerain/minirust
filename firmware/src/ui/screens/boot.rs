//! Écran de démarrage, façon noyau Linux : une ligne par étape, horodatée, écrite dès que
//! l'étape est finie. Rien n'attend l'écran : il reste affiché exactement le temps du
//! démarrage, puis l'accueil le recouvre.
use crate::engine::storage::drives::{Drive, Drives};
use crate::ui::components::console::{Console, Line};
use crate::ui::context::Context;
use echo_sdk::display::rgb;
use echo_sdk::{clock, cpu};

const STAMP: u16 = rgb(110, 200, 110);
const TEXT: u16 = rgb(220, 220, 220);
const WARNING: u16 = rgb(255, 190, 60);
const SECTORS_PER_MEGABYTE: u32 = 2048;
/// Identifiant du Cortex-M3 dans `CPUID`, bits 15:4.
const CORTEX_M3: u32 = 0xC23;

pub struct BootLog {
    console: Console,
}

/// `[   0.123] ` : secondes depuis le démarrage de l'horloge.
fn stamped() -> Line {
    let ms = clock::now_ms();
    Line::new().text("[", STAMP).number(ms / 1000, 4, STAMP).text(".", STAMP).number(ms % 1000 / 100, 1, STAMP).number(ms % 100 / 10, 1, STAMP).number(ms % 10, 1, STAMP).text("] ", STAMP)
}

/// « 7.4 GO » ou « 486 MO ».
fn size(line: Line, sectors: u32) -> Line {
    let megabytes = sectors / SECTORS_PER_MEGABYTE;
    if megabytes < 1024 {
        return line.number(megabytes, 1, TEXT).text(" MO", TEXT);
    }
    let tenths = megabytes * 10 / 1024;
    line.number(tenths / 10, 1, TEXT).text(".", TEXT).number(tenths % 10, 1, TEXT).text(" GO", TEXT)
}

impl BootLog {
    /// Efface l'écran et écrit ce qui est déjà en route : processeur et écran.
    pub fn start() -> BootLog {
        let mut log = BootLog { console: Console::new() };
        log.print(Line::new().text("ECHO-FIRMWARE 0.1 (RUST) - SNOWSKY ECHO MINI", TEXT));
        let id = cpu::id();
        let core = if id >> 4 & 0xFFF == CORTEX_M3 { "CORTEX-M3 R" } else { "CPU INCONNU R" };
        log.print(
            stamped().text("CPU: ", TEXT).text(core, TEXT).number(id >> 20 & 0xF, 1, TEXT).text("P", TEXT).number(id & 0xF, 1, TEXT).text(", ", TEXT).number(clock::core_hz() / 1_000_000, 1, TEXT).text(" MHZ", TEXT),
        );
        log.print(stamped().text("ECRAN: ST7789 320X170", TEXT));
        log
    }

    fn print(&mut self, line: Line) {
        self.console.print(&line);
    }

    /// Les supports trouvés.
    pub fn storage(&mut self, drives: &mut Drives) {
        for (drive, name) in [(Drive::Internal, "MEMOIRE INTERNE: "), (Drive::Card, "CARTE SD: ")] {
            let line = stamped().text(name, TEXT);
            let line = match drives.volume(drive) {
                Some(volume) => size(line, volume.total_sectors()).text(", FAT32", TEXT),
                None if drive == Drive::Internal => line.text("ABSENTE", WARNING),
                None => line.text("ABSENTE", TEXT),
            };
            self.print(line);
        }
    }

    /// Réglages, images et heure : tout est prêt.
    pub fn ready(&mut self, ctx: &Context) {
        let now = ctx.wall_clock.now();
        self.print(
            stamped().text("HORLOGE: ", TEXT).number(now.year as u32, 4, TEXT).text("-", TEXT).number(now.month as u32 / 10, 1, TEXT).number(now.month as u32 % 10, 1, TEXT).text("-", TEXT).number(now.day as u32 / 10, 1, TEXT).number(now.day as u32 % 10, 1, TEXT).text(" ", TEXT).number(now.hour as u32 / 10, 1, TEXT).number(now.hour as u32 % 10, 1, TEXT).text(":", TEXT).number(now.minute as u32 / 10, 1, TEXT).number(now.minute as u32 % 10, 1, TEXT),
        );
        self.print(stamped().text("REGLAGES ET IMAGES CHARGES", TEXT));
        self.print(stamped().text("PRET.", TEXT));
    }
}
