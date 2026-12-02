//! Écran de démarrage, façon noyau Linux : une ligne par étape, horodatée, écrite dès que
//! l'étape est finie. Rien n'attend l'écran : il reste affiché exactement le temps du
//! démarrage, puis l'accueil le recouvre.
use crate::engine::storage::drives::{Drive, Drives};
use crate::engine::storage::layout;
use crate::ui::components::console::{Console, Line};
use crate::ui::context::Context;
use minirust_sdk::display::rgb;
use minirust_sdk::mmc::{self, Host, EMMC, SECTOR};
use minirust_sdk::{clock, cpu, interrupts, keys};

const STAMP: u16 = rgb(110, 200, 110);
const TEXT: u16 = rgb(220, 220, 220);
const WARNING: u16 = rgb(255, 190, 60);
const SECTORS_PER_MEGABYTE: u32 = 2048;
/// Où le firmware cherche son image (ressources, décodeurs) dans la mémoire interne.
const FIRMWARE_LBA: u32 = 0x2000;
/// Signature d'une image RKnano, à l'octet 0x1F8 de son premier secteur.
const IMAGE_MAGIC: &[u8; 8] = b"RKnanoFW";
const MAGIC_AT: usize = 0x1F8;
/// Identifiant du Cortex-M3 dans `CPUID`, bits 15:4.
const CORTEX_M3: u32 = 0xC23;

pub struct BootLog {
    console: Console,
    /// Une anomalie a été écrite : l'écran attend une touche avant de laisser place à
    /// l'accueil, pour qu'on puisse la lire sur un vrai lecteur.
    trouble: bool,
}

fn failure(line: Line, protocol: &str, failed: Option<(u32, mmc::Error)>) -> Line {
    let line = line.text(protocol, TEXT);
    match failed {
        None => line.text("OK", TEXT),
        Some((command, error)) => line
            .text("ECHEC CMD", WARNING)
            .number(command, 1, WARNING)
            .text(if error == mmc::Error::NoResponse { " SANS REPONSE" } else { " DELAI" }, WARNING),
    }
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
        let mut log = BootLog { console: Console::new(), trouble: false };
        log.print(Line::new().text("MINIRUST 0.1 (RUST) - SNOWSKY ECHO MINI", TEXT));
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

    /// Initialisation de la mémoire interne, protocole par protocole, puis relecture de
    /// l'en-tête de l'image là où le firmware va chercher ses ressources.
    fn internal_details(&mut self, drives: &Drives) {
        let report = drives.report;
        let line = failure(stamped(), "EMMC: ", report.emmc);
        let line = if report.emmc.is_some() { failure(line.text(", ", TEXT), "SD: ", report.sd) } else { line };
        self.trouble |= report.kind.is_none();
        self.print(line);
        if report.kind.is_none() {
            return;
        }
        let host = Host { base: EMMC };
        let mut sector = [0u8; SECTOR];
        for lba in [FIRMWARE_LBA, 0] {
            let line = stamped().text("IMAGE LBA ", TEXT).hex(lba, 4, TEXT).text(": ", TEXT);
            let line = match host.read(lba, &mut sector) {
                Err(_) => line.text("LECTURE EN ECHEC", WARNING),
                Ok(()) if &sector[MAGIC_AT..MAGIC_AT + 8] == IMAGE_MAGIC => line.text("RKNANOFW OK", TEXT),
                Ok(()) => {
                    let first = u32::from_be_bytes([sector[0], sector[1], sector[2], sector[3]]);
                    let magic = u32::from_be_bytes([sector[MAGIC_AT], sector[MAGIC_AT + 1], sector[MAGIC_AT + 2], sector[MAGIC_AT + 3]]);
                    line.hex(first, 8, WARNING).text(" ... ", WARNING).hex(magic, 8, WARNING)
                }
            };
            let found = &sector[MAGIC_AT..MAGIC_AT + 8] == IMAGE_MAGIC;
            if lba == FIRMWARE_LBA {
                self.trouble |= !found;
            }
            self.print(line);
            if found && lba == FIRMWARE_LBA {
                break;
            }
        }
    }

    /// Disposition lue dans l'IDB, et ce qu'on trouve à l'emplacement calculé du MBR.
    fn layout_details(&mut self, drives: &Drives) {
        if drives.report.kind.is_none() {
            return;
        }
        let line = stamped().text("IDB: ", TEXT);
        let line = match layout::system_mib() {
            Some(mib) => line.text("SYSTEME ", TEXT).number(mib, 1, TEXT).text(" MO", TEXT),
            None => line.text("ILLISIBLE", WARNING),
        };
        self.print(line.text(", MBR ", TEXT).hex(layout::mbr(), 6, TEXT));
        if !layout::private_ok() {
            self.trouble = true;
            self.print(stamped().text("REGLAGES ET MEDIATHEQUE NON ENREGISTRES", WARNING));
        }
        let mut sector = [0u8; SECTOR];
        let host = Host { base: EMMC };
        if host.read(layout::mbr(), &mut sector).is_ok() {
            let start = u32::from_le_bytes([sector[0x1C6], sector[0x1C7], sector[0x1C8], sector[0x1C9]]);
            let ok = sector[0x1FE] == 0x55 && sector[0x1FF] == 0xAA;
            let ink = if ok { TEXT } else { WARNING };
            self.print(
                stamped()
                    .text("MBR: SIGNATURE ", ink)
                    .hex(u32::from(sector[0x1FE]) << 8 | u32::from(sector[0x1FF]), 4, ink)
                    .text(", TYPE ", ink)
                    .hex(u32::from(sector[0x1C2]), 2, ink)
                    .text(" @", ink)
                    .hex(start, 6, ink),
            );
        }
    }

    /// Les supports trouvés.
    pub fn storage(&mut self, drives: &mut Drives) {
        self.internal_details(drives);
        self.layout_details(drives);
        for (drive, name) in [(Drive::Internal, "MEMOIRE INTERNE: "), (Drive::Card, "CARTE SD: ")] {
            let line = stamped().text(name, TEXT);
            let inserted = drives.card_inserted();
            let line = match drives.volume(drive) {
                Some(volume) => size(line, volume.total_sectors()).text(", ", TEXT).text(volume.kind(), TEXT),
                None if drive == Drive::Internal => {
                    self.trouble = true;
                    line.text("ABSENTE", WARNING)
                }
                None if inserted => line.text("ILLISIBLE (FAT32 OU EXFAT ATTENDU)", WARNING),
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
        if self.trouble {
            self.print(Line::new().text("ANOMALIE CI-DESSUS : APPUIE SUR UNE TOUCHE", WARNING));
            while keys::pressed().is_some() {
                interrupts::sleep();
            }
            while keys::pressed().is_none() {
                interrupts::sleep();
            }
        }
    }
}
