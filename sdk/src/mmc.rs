//! Contrôleur de stockage DesignWare : eMMC interne et carte microSD.
//!
//! Le stockage se lit par secteurs de 512 octets. On envoie une commande (le
//! numéro de secteur en argument), puis on récupère les données dans une FIFO.
//! Deux protocoles proches : `init_emmc` pour la mémoire interne du modèle 8 Go,
//! `init_sd` pour une carte microSD (et pour la puce interne du modèle 512 Mo).
use crate::gpio::Pin;
use crate::reg;

pub const SD: u32 = 0x6002_0000;
pub const EMMC: u32 = 0x6003_0000;

const CTRL: u32 = 0x00;
const PWREN: u32 = 0x04;
const CLKDIV: u32 = 0x08;
const CLKSRC: u32 = 0x0C;
const CLKENA: u32 = 0x10;
const TMOUT: u32 = 0x14;
const CTYPE: u32 = 0x18;
const INTMASK: u32 = 0x24;
const FIFOTH: u32 = 0x4C;
const DEBNCE: u32 = 0x64;
const BLKSIZ: u32 = 0x1C;
const BYTCNT: u32 = 0x20;
const CMDARG: u32 = 0x28;
const CMD: u32 = 0x2C;
const RESP0: u32 = 0x30;
const RINTSTS: u32 = 0x44;
const STATUS: u32 = 0x48;
const FIFO: u32 = 0x200;

const CMD_START: u32 = 1 << 31;
const CMD_USE_HOLD: u32 = 1 << 29;
const CMD_WAIT_PREVIOUS: u32 = 1 << 13;
const CMD_DATA: u32 = 1 << 9;
const CMD_RESPONSE: u32 = 1 << 6;
const CMD_LONG: u32 = 1 << 7;
const INT_DONE: u32 = 1 << 2;
const INT_DATA_OVER: u32 = 1 << 3;
const INT_RESPONSE_TIMEOUT: u32 = 1 << 8;
/// Erreurs d'un transfert de données : CRC, délai, FIFO, bits de début et de fin.
const DATA_ERRORS: u32 = 1 << 7 | 1 << 9 | 1 << 10 | 1 << 11 | 1 << 13 | 1 << 15;
/// Lectures tentées avant d'abandonner, quand le contrôleur signale une erreur de données.
const READ_TRIES: u32 = 3;
/// Lectures refaites depuis l'allumage après une erreur de données.
static DATA_ERROR_COUNT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// Erreurs de données vues depuis l'allumage (chacune suivie d'une nouvelle lecture).
pub fn data_errors() -> u32 {
    DATA_ERROR_COUNT.load(core::sync::atomic::Ordering::Relaxed)
}
const ALL: u32 = 0xFFFF_FFFF;
const RESET_ALL: u32 = 0x7;
const FIFO_RESET: u32 = 1 << 1;
const FIFO_COUNT_SHIFT: u32 = 17;
const FIFO_COUNT_MASK: u32 = 0x1FFF;
const POLL_LIMIT: u32 = 2_000_000;
const OCR_SECTOR_MODE: u32 = 0x40FF_8000;
const OCR_READY: u32 = 1 << 31;
const CARD_RCA: u32 = 2 << 16;
const SD_INTERFACE_CHECK: u32 = 0x1AA;
const SD_OCR_HIGH_CAPACITY: u32 = 0x40FF_8000;
const CMD_WRITE: u32 = 1 << 10;
/// Commande d'arrêt d'un transfert en cours (CMD12), comme l'origine.
const CMD_STOP_ABORT: u32 = 1 << 14;
const SD_INIT_TRIES: u32 = 1000;
/// Valeurs relevées sur le firmware d'origine.
const FIFO_THRESHOLDS: u32 = 0x300F_0010;
const DEBOUNCE: u32 = 0x0009_27C0;
const TIMEOUTS: u32 = 0xFFFF_FF40;
const INTERRUPT_MASK: u32 = 0x283C;
const CTRL_INTERRUPTS: u32 = 0x10;
const CLOCK_ON: u32 = 0x0001_0001;
const CLOCK_UPDATE: u32 = CMD_START | CMD_USE_HOLD | CMD_WAIT_PREVIOUS | CMD_CLOCK_ONLY;
const CMD_CLOCK_ONLY: u32 = 1 << 21;
const CMD_SEND_INIT: u32 = 1 << 15;
const CMD_CHECK_CRC: u32 = 1 << 8;
const STATUS_BUSY: u32 = 1 << 9;
const STATUS_FIFO_FULL: u32 = 1 << 3;
/// Diviseur de la carte, avant et après l'identification.
const DIVIDER_SLOW: u32 = 1;
const DIVIDER_FAST: u32 = 4;
/// Porte d'horloge du contrôleur de la carte microSD : bit 8 de `0x40180084`, écriture
/// masquée, 0 = ouverte.
const CRU_GATES_84: u32 = 0x4018_0084;
const CARD_CONTROLLER_CLOCK_ON: u32 = 0x0100_0000;
/// Horloge du contrôleur, dans le CRU. Lente pour l'identification, rapide ensuite.
const CRU_STORAGE_CLOCK: u32 = 0x4018_0030;
const EMMC_CLOCK_FAST: u32 = 0x9F00_8000;
/// Une SD NAND sur le contrôleur de la mémoire interne (le 512 Mo) : réglage de l'origine
/// après l'initialisation, avec un diviseur de contrôleur nul. Relevé sur MINIV400.
const SD_NAND_CLOCK_FAST: u32 = 0x9F00_0100;
const DIVIDER_NONE: u32 = 0;
/// Largeur du bus de données : `CTYPE` à 1, et l'argument d'ACMD6 qui l'annonce à la carte.
const BUS_4_BITS: u32 = 1;
const ACMD6_4_BITS: u32 = 2;
/// Carte microSD après identification, source PLL (bit 7 à 0) : diviseur 32 avec le cœur à
/// 232 MHz (PLL à 1392 MHz, carte vers 5,4 MHz après `DIVIDER_FAST`), comme l'origine quand
/// elle lit la carte. À 96 MHz, la PLL ne sort que 96 MHz : ce même diviseur laissait la carte
/// vers 375 kHz, quatorze fois trop lente (son haché, médiathèque interminable). Le diviseur 2
/// y donne 48 MHz, soit 6 MHz pour la carte. Le champ vaut diviseur − 1, et le bit 7 choisirait
/// le quartz à 24 MHz (routine de l'origine `0x0305F832`).
const SD_CLOCK_232: u32 = 0x009F_001F;
const SD_CLOCK_96: u32 = 0x009F_0001;
/// Pendant l'identification : quartz à 24 MHz divisé par 32 (valeur de l'origine au départ).
const SD_CLOCK_IDENTIFY: u32 = 0x009F_009F;

/// À l'état bas quand une carte est dans le lecteur.
const CARD_DETECT: Pin = Pin::new(0, 11);

/// Horloge de la SD NAND (512 Mo) avec le cœur à 232 MHz : relevée sur l'origine, qui la
/// règle juste après avoir changé d'horloge. La source suit la PLL, qui sort alors 1392 MHz.
const SD_NAND_CLOCK_232: u32 = 0x9F00_1B00;

/// Vrai si la mémoire interne est une SD NAND (le 512 Mo) : seule son horloge est connue à
/// 232 MHz, le changement de vitesse ne se fait que pour elle.
pub fn internal_is_sd_nand() -> bool {
    INTERNAL_SD_NAND.load(core::sync::atomic::Ordering::Relaxed)
}

static INTERNAL_SD_NAND: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// La carte microSD est passée à sa vitesse de lecture : son horloge suit alors le cœur.
static SD_CARD_FAST: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Recale les horloges du stockage sur celle du cœur. Appelée par `clock::set_core_clock`
/// à chaque changement de vitesse, et par l'initialisation de chaque contrôleur.
pub(crate) fn follow_core_clock() {
    use core::sync::atomic::Ordering::Relaxed;
    let fast = crate::clock::core_hz() > 150_000_000;
    if internal_is_sd_nand() {
        reg::write(CRU_STORAGE_CLOCK, if fast { SD_NAND_CLOCK_232 } else { SD_NAND_CLOCK_FAST });
    }
    if SD_CARD_FAST.load(Relaxed) {
        reg::write(CRU_STORAGE_CLOCK, if fast { SD_CLOCK_232 } else { SD_CLOCK_96 });
    }
}

/// Vrai si une carte microSD est insérée.
pub fn card_present() -> bool {
    !CARD_DETECT.is_high()
}

pub const SECTOR: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    NoResponse,
    Timeout,
    /// Données reçues avec une erreur (CRC, bits de début ou de fin, FIFO).
    Corrupted,
}

/// Dernière commande refusée : numéro et nature, pour l'écran de démarrage. Sur un vrai
/// lecteur sans câble série, c'est le seul moyen de savoir où l'initialisation s'arrête.
static LAST_FAILURE: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(u32::MAX);

/// Numéro de la dernière commande en échec, et son erreur ; `None` si aucune n'a échoué.
pub fn last_failure() -> Option<(u32, Error)> {
    let value = LAST_FAILURE.load(core::sync::atomic::Ordering::Relaxed);
    (value != u32::MAX).then(|| (value & 0xFF, if value >> 8 == 0 { Error::NoResponse } else { Error::Timeout }))
}

/// Marque, dans `last_failure`, une écriture refusée après sa commande (données).
pub const WRITE_DATA_STAGE: u32 = 0x80;
/// Durée accordée à une carte occupée : la norme SD permet 250 ms pour une écriture, et une
/// SD NAND qui efface un bloc approche de ce temps. Compter les lectures de registre ne
/// suffit pas : à 232 MHz, 2 millions de lectures passent plus vite.
const BUSY_LIMIT_MS: u32 = 500;
/// Garde-fou si le compteur de temps était arrêté.
const BUSY_POLL_CAP: u32 = 64 * POLL_LIMIT;

/// Attend `ready`, au moins `POLL_LIMIT` essais et `BUSY_LIMIT_MS` ; faux si trop long.
fn wait_for(ready: impl Fn() -> bool) -> bool {
    let start = crate::clock::now_ms();
    let mut polls = 0u32;
    loop {
        if ready() {
            return true;
        }
        polls += 1;
        if polls >= BUSY_POLL_CAP
            || (polls >= POLL_LIMIT && crate::clock::now_ms().wrapping_sub(start) >= BUSY_LIMIT_MS)
        {
            return false;
        }
    }
}

/// Durée maximale d'une écriture, données comprises : une carte bloquée faisait attendre
/// 500 ms par mot, plus d'une minute par secteur, et le PC abandonnait le lecteur.
const WRITE_LIMIT_MS: u32 = 2000;

/// État du contrôleur au dernier échec d'écriture : `STATUS`, `RINTSTS`, mots déjà envoyés.
const ZERO: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static WRITE_STATE: [core::sync::atomic::AtomicU32; 3] = [ZERO; 3];

fn note_write_state(base: u32, words: u32) {
    use core::sync::atomic::Ordering::Relaxed;
    WRITE_STATE[0].store(reg::read(base + STATUS), Relaxed);
    WRITE_STATE[1].store(reg::read(base + RINTSTS), Relaxed);
    WRITE_STATE[2].store(words, Relaxed);
}

/// `STATUS`, `RINTSTS` et mots envoyés au dernier échec d'écriture (diagnostic).
pub fn last_write_state() -> [u32; 3] {
    let load = |i: usize| WRITE_STATE[i].load(core::sync::atomic::Ordering::Relaxed);
    [load(0), load(1), load(2)]
}

fn note_failure(index: u32, error: Error) -> Error {
    let kind = if error == Error::NoResponse { 0 } else { 1 };
    LAST_FAILURE.store(index | kind << 8, core::sync::atomic::Ordering::Relaxed);
    error
}

/// Bit CCS de la réponse à ACMD41 : à 1, carte haute capacité (SDHC), adressée en secteurs.
const OCR_HIGH_CAPACITY: u32 = 1 << 30;
/// Contrôleurs dont la carte s'adresse en octets (SDSC, 2 Go au plus) : bit 0 pour la
/// mémoire interne, bit 1 pour la carte microSD. Le 512 Mo a une SDSC en interne : lue en
/// secteurs, elle rendait des zéros. L'origine lit ce bit, et nous aussi désormais.
static BYTE_ADDRESSED: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

#[derive(Clone, Copy)]
pub struct Host {
    pub base: u32,
}

impl Host {
    /// Attend que la carte ait fini : une écriture continue après la fin du transfert.
    fn wait_idle(&self) -> Result<(), Error> {
        if wait_for(|| reg::read(self.base + STATUS) & STATUS_BUSY == 0) {
            Ok(())
        } else {
            Err(Error::Timeout)
        }
    }

    /// Fait prendre en compte un changement d'horloge par le contrôleur.
    fn update_clock(&self) -> Result<(), Error> {
        reg::write(self.base + CMD, CLOCK_UPDATE);
        for _ in 0..POLL_LIMIT {
            if reg::read(self.base + CMD) & CMD_START == 0 {
                return Ok(());
            }
        }
        Err(Error::Timeout)
    }

    fn set_divider(&self, divider: u32) -> Result<(), Error> {
        reg::write(self.base + CLKENA, 0);
        self.update_clock()?;
        reg::write(self.base + CLKDIV, divider);
        self.update_clock()?;
        reg::write(self.base + CLKENA, CLOCK_ON);
        self.update_clock()
    }

    /// Met le contrôleur en route, dans l'ordre du firmware d'origine.
    fn setup(&self) -> Result<(), Error> {
        let b = self.base;
        if b == SD {
            // Identification sur le quartz, comme l'origine : une carte réinsérée repartait
            // sinon de l'horloge rapide de la précédente.
            SD_CARD_FAST.store(false, core::sync::atomic::Ordering::Relaxed);
            reg::write(CRU_STORAGE_CLOCK, SD_CLOCK_IDENTIFY);
        }
        reg::write(b + CTRL, RESET_ALL);
        for _ in 0..POLL_LIMIT {
            if reg::read(b + CTRL) & RESET_ALL == 0 {
                break;
            }
        }
        reg::write(b + FIFOTH, FIFO_THRESHOLDS);
        reg::write(b + CTYPE, 0);
        reg::write(b + CLKSRC, 0);
        reg::write(b + DEBNCE, DEBOUNCE);
        reg::write(b + TMOUT, TIMEOUTS);
        reg::write(b + RINTSTS, ALL);
        reg::write(b + INTMASK, INTERRUPT_MASK);
        reg::write(b + CTRL, CTRL_INTERRUPTS);
        reg::write(b + PWREN, 1);
        self.set_divider(DIVIDER_SLOW)
    }

    /// Passe à la vitesse normale, une fois la carte identifiée.
    fn go_fast(&self) -> Result<(), Error> {
        if self.base == EMMC {
            reg::write(CRU_STORAGE_CLOCK, EMMC_CLOCK_FAST);
        } else {
            SD_CARD_FAST.store(true, core::sync::atomic::Ordering::Relaxed);
            follow_core_clock();
        }
        self.set_divider(DIVIDER_FAST)
    }

    fn command(&self, index: u32, argument: u32, flags: u32) -> Result<u32, Error> {
        self.raw_command(index, argument, flags).map_err(|e| note_failure(index, e))
    }

    fn raw_command(&self, index: u32, argument: u32, flags: u32) -> Result<u32, Error> {
        let b = self.base;
        reg::write(b + RINTSTS, ALL);
        reg::write(b + CMDARG, argument);
        self.wait_idle()?;
        reg::write(b + CMD, CMD_START | CMD_USE_HOLD | CMD_WAIT_PREVIOUS | flags | index);
        for _ in 0..POLL_LIMIT {
            let s = reg::read(b + RINTSTS);
            if s & INT_RESPONSE_TIMEOUT != 0 {
                return Err(Error::NoResponse);
            }
            if s & INT_DONE != 0 {
                return Ok(reg::read(b + RESP0));
            }
        }
        Err(Error::Timeout)
    }

    fn slot(&self) -> u32 {
        if self.base == EMMC {
            1
        } else {
            2
        }
    }

    fn set_byte_addressed(&self, bytes: bool) {
        if bytes {
            BYTE_ADDRESSED.fetch_or(self.slot(), core::sync::atomic::Ordering::Relaxed);
        } else {
            BYTE_ADDRESSED.fetch_and(!self.slot(), core::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Vrai si la carte de ce contrôleur s'adresse en octets (SDSC).
    pub fn byte_addressed(&self) -> bool {
        BYTE_ADDRESSED.load(core::sync::atomic::Ordering::Relaxed) & self.slot() != 0
    }

    /// Argument d'une commande de lecture ou d'écriture pour le secteur `lba`.
    fn address(&self, lba: u32) -> u32 {
        if self.byte_addressed() {
            lba * SECTOR as u32
        } else {
            lba
        }
    }

    /// Initialise une mémoire eMMC : réinitialisation, identification, sélection.
    pub fn init_emmc(&self) -> Result<(), Error> {
        self.setup()?;
        // Mode secteur demandé à CMD1 ; une eMMC de 2 Go au plus pourrait le refuser.
        self.set_byte_addressed(false);
        self.command(0, 0, CMD_SEND_INIT | CMD_CHECK_CRC)?;
        for _ in 0..1000 {
            if self.command(1, OCR_SECTOR_MODE, CMD_RESPONSE)? & OCR_READY != 0 {
                break;
            }
        }
        self.command(2, 0, CMD_RESPONSE | CMD_LONG | CMD_CHECK_CRC)?;
        self.command(3, CARD_RCA, CMD_RESPONSE | CMD_CHECK_CRC)?;
        self.go_fast()?;
        self.command(7, CARD_RCA, CMD_RESPONSE | CMD_CHECK_CRC)?;
        self.command(16, SECTOR as u32, CMD_RESPONSE | CMD_CHECK_CRC)?;
        Ok(())
    }

    /// Initialise une carte SD : identification, puis sélection.
    pub fn init_sd(&self) -> Result<(), Error> {
        if self.base == SD {
            // L'horloge du contrôleur de la carte : `board::init`, recopié d'un démarrage de
            // l'origine sans carte, la referme. Avec une carte, l'origine la laisse ouverte.
            // L'émulateur ignore les horloges ; sur le vrai lecteur, la carte restait muette.
            reg::write(CRU_GATES_84, CARD_CONTROLLER_CLOCK_ON);
        }
        self.setup()?;
        self.command(0, 0, CMD_SEND_INIT | CMD_CHECK_CRC)?;
        self.command(8, SD_INTERFACE_CHECK, CMD_RESPONSE)?;
        let mut ocr = 0;
        for _ in 0..SD_INIT_TRIES {
            self.command(55, 0, CMD_RESPONSE)?;
            ocr = self.command(41, SD_OCR_HIGH_CAPACITY, CMD_RESPONSE)?;
            if ocr & OCR_READY != 0 {
                break;
            }
        }
        if ocr & OCR_READY == 0 {
            return Err(Error::Timeout);
        }
        self.set_byte_addressed(ocr & OCR_HIGH_CAPACITY == 0);
        self.command(2, 0, CMD_RESPONSE | CMD_LONG)?;
        // La carte choisit elle-même son adresse et la renvoie dans sa réponse.
        let rca = self.command(3, 0, CMD_RESPONSE)? & 0xFFFF_0000;
        self.command(7, rca, CMD_RESPONSE)?;
        self.command(16, SECTOR as u32, CMD_RESPONSE)?;
        // Bus de 4 bits, comme l'origine : sur un fil, la lecture est quatre fois plus lente.
        self.command(55, rca, CMD_RESPONSE)?;
        self.command(6, ACMD6_4_BITS, CMD_RESPONSE)?;
        reg::write(self.base + CTYPE, BUS_4_BITS);
        if self.base == EMMC {
            // SD NAND du 512 Mo : l'horloge de l'origine, sans diviser. Le réglage de l'eMMC
            // du 8 Go, avec un diviseur de 4, rendait l'interface très lente sur le vrai lecteur.
            INTERNAL_SD_NAND.store(true, core::sync::atomic::Ordering::Relaxed);
            follow_core_clock();
            self.set_divider(DIVIDER_NONE)?;
        } else {
            self.go_fast()?;
        }
        Ok(())
    }

    /// Écrit un secteur de 512 octets.
    pub fn write(&self, lba: u32, data: &[u8; SECTOR]) -> Result<(), Error> {
        self.write_once(24, lba, data)
    }

    /// Écrit `data.len() / SECTOR` secteurs consécutifs d'une seule commande (CMD25, puis
    /// CMD12) : la carte efface et programme d'un coup, bien plus vite qu'un CMD24 par secteur.
    pub fn write_blocks(&self, lba: u32, data: &[u8]) -> Result<(), Error> {
        if data.len() <= SECTOR {
            return self.write_once(24, lba, &data[..SECTOR]);
        }
        let written = self.write_once(25, lba, data);
        // La carte attend l'arrêt même après une erreur ; la commande suivante attendra
        // qu'elle ait fini de programmer (`wait_idle`).
        let stopped = self.command(12, 0, CMD_RESPONSE | CMD_CHECK_CRC | CMD_STOP_ABORT);
        written.and(stopped.map(|_| ()))
    }

    fn write_once(&self, index: u32, lba: u32, data: &[u8]) -> Result<(), Error> {
        let b = self.base;
        let bytes = data.len() / SECTOR * SECTOR;
        let data = &data[..bytes];
        // Rien de resté d'une lecture : ces mots partiraient en tête du secteur écrit.
        self.reset_fifo();
        reg::write(b + BLKSIZ, SECTOR as u32);
        reg::write(b + BYTCNT, bytes as u32);
        self.command(index, self.address(lba), CMD_RESPONSE | CMD_DATA | CMD_WRITE)?;
        let started = crate::clock::now_ms();
        for (sent, w) in data.chunks_exact(4).enumerate() {
            // La FIFO est plus petite qu'un secteur : on suit le rythme de la carte, qui peut
            // rester occupée longtemps entre deux secteurs d'un CMD25 (elle programme). Attente
            // bornée en temps pour toute l'écriture, et abandon si elle expire : un mot écrit
            // dans une FIFO pleine était perdu, tout le reste décalé, et l'écriture échouait
            // (vrai lecteur, copie par USB, 23/11/2026).
            while reg::read(b + STATUS) & STATUS_FIFO_FULL != 0 {
                if crate::clock::now_ms().wrapping_sub(started) > WRITE_LIMIT_MS {
                    note_write_state(b, sent as u32);
                    return Err(note_failure(WRITE_DATA_STAGE | index, Error::Timeout));
                }
            }
            reg::write(b + FIFO, u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
        }
        // Le contrôleur ne signale la fin qu'une fois la carte sortie de « occupée ».
        if !wait_for(|| reg::read(b + RINTSTS) & (INT_DATA_OVER | DATA_ERRORS) != 0) {
            note_write_state(b, (bytes / 4) as u32);
            return Err(note_failure(WRITE_DATA_STAGE | index, Error::Timeout));
        }
        // CRC refusé par la carte, ou délai dépassé de son côté : le secteur n'est pas écrit.
        if reg::read(b + RINTSTS) & DATA_ERRORS != 0 {
            note_write_state(b, (bytes / 4) as u32);
            return Err(note_failure(WRITE_DATA_STAGE | index, Error::Corrupted));
        }
        Ok(())
    }

    /// Vide la FIFO avant un transfert. Après CMD18, la carte a pu envoyer le début du
    /// secteur suivant avant l'arrêt (CMD12) : ces mots restaient dans la FIFO et la lecture
    /// d'après les rendait en premier. Sur le vrai lecteur, la pochette lue juste après la
    /// musique sortait brouillée ; l'émulateur n'envoie jamais un mot de trop.
    fn reset_fifo(&self) {
        let b = self.base;
        reg::write(b + CTRL, reg::read(b + CTRL) | FIFO_RESET);
        wait_for(|| reg::read(b + CTRL) & FIFO_RESET == 0);
    }

    /// Lit `out.len() / SECTOR` secteurs consécutifs d'une seule commande (CMD18, puis CMD12),
    /// comme l'origine pendant la lecture. Un CMD17 par secteur coûtait ~1,3 ms par secteur sur
    /// le vrai lecteur : 85 ms pour une demande du décodeur, et le son se hachait.
    pub fn read_blocks(&self, lba: u32, out: &mut [u8]) -> Result<(), Error> {
        self.retry(|| self.read_once(18, lba, out))
    }

    /// Lit un secteur de 512 octets.
    pub fn read(&self, lba: u32, out: &mut [u8; SECTOR]) -> Result<(), Error> {
        self.retry(|| self.read_once(17, lba, out))
    }

    /// Refait une lecture que le contrôleur a signalée fausse. Le pilote acceptait tout : sur
    /// le vrai lecteur, une pochette lue sur la carte sortait brouillée.
    fn retry(&self, mut read: impl FnMut() -> Result<(), Error>) -> Result<(), Error> {
        let mut result = Err(Error::Timeout);
        for _ in 0..READ_TRIES {
            result = read();
            if result != Err(Error::Corrupted) {
                break;
            }
            DATA_ERROR_COUNT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        }
        result
    }

    /// Une lecture : CMD17 pour un secteur, CMD18 (puis CMD12) pour plusieurs.
    fn read_once(&self, index: u32, lba: u32, out: &mut [u8]) -> Result<(), Error> {
        let b = self.base;
        let bytes = out.len() / SECTOR * SECTOR;
        self.reset_fifo();
        reg::write(b + BLKSIZ, SECTOR as u32);
        reg::write(b + BYTCNT, bytes as u32);
        self.command(index, self.address(lba), CMD_RESPONSE | CMD_DATA)?;
        let mut done = 0;
        let mut idle = 0;
        while done < bytes && idle <= POLL_LIMIT {
            let waiting = reg::read(b + STATUS) >> FIFO_COUNT_SHIFT & FIFO_COUNT_MASK;
            idle = if waiting == 0 { idle + 1 } else { 0 };
            for _ in 0..waiting {
                let w = reg::read(b + FIFO);
                if done < bytes {
                    out[done..done + 4].copy_from_slice(&w.to_le_bytes());
                    done += 4;
                }
            }
        }
        wait_for(|| reg::read(b + RINTSTS) & (INT_DATA_OVER | DATA_ERRORS) != 0);
        let errors = reg::read(b + RINTSTS) & DATA_ERRORS;
        if index == 18 {
            self.command(12, 0, CMD_RESPONSE | CMD_CHECK_CRC | CMD_STOP_ABORT)?;
        }
        if done < bytes {
            return Err(note_failure(index, Error::Timeout));
        }
        if errors != 0 {
            return Err(Error::Corrupted);
        }
        Ok(())
    }
}
