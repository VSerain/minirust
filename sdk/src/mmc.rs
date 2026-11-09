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
const ALL: u32 = 0xFFFF_FFFF;
const RESET_ALL: u32 = 0x7;
const FIFO_COUNT_SHIFT: u32 = 17;
const FIFO_COUNT_MASK: u32 = 0x1FFF;
const POLL_LIMIT: u32 = 2_000_000;
const OCR_SECTOR_MODE: u32 = 0x40FF_8000;
const OCR_READY: u32 = 1 << 31;
const CARD_RCA: u32 = 2 << 16;
const SD_INTERFACE_CHECK: u32 = 0x1AA;
const SD_OCR_HIGH_CAPACITY: u32 = 0x40FF_8000;
const CMD_WRITE: u32 = 1 << 10;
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
/// Horloge du contrôleur, dans le CRU. Lente pour l'identification, rapide ensuite.
const CRU_STORAGE_CLOCK: u32 = 0x4018_0030;
const EMMC_CLOCK_FAST: u32 = 0x9F00_8000;
const SD_CLOCK_FAST: u32 = 0x009F_0080;

/// À l'état bas quand une carte est dans le lecteur.
const CARD_DETECT: Pin = Pin::new(0, 11);

/// Vrai si une carte microSD est insérée.
pub fn card_present() -> bool {
    !CARD_DETECT.is_high()
}

pub const SECTOR: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    NoResponse,
    Timeout,
}

#[derive(Clone, Copy)]
pub struct Host {
    pub base: u32,
}

impl Host {
    /// Attend que la carte ait fini : une écriture continue après la fin du transfert.
    fn wait_idle(&self) -> Result<(), Error> {
        for _ in 0..POLL_LIMIT {
            if reg::read(self.base + STATUS) & STATUS_BUSY == 0 {
                return Ok(());
            }
        }
        Err(Error::Timeout)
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
        reg::write(CRU_STORAGE_CLOCK, if self.base == EMMC { EMMC_CLOCK_FAST } else { SD_CLOCK_FAST });
        self.set_divider(DIVIDER_FAST)
    }

    fn command(&self, index: u32, argument: u32, flags: u32) -> Result<u32, Error> {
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

    /// Initialise une mémoire eMMC : réinitialisation, identification, sélection.
    pub fn init_emmc(&self) -> Result<(), Error> {
        self.setup()?;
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
        self.setup()?;
        self.command(0, 0, CMD_SEND_INIT | CMD_CHECK_CRC)?;
        self.command(8, SD_INTERFACE_CHECK, CMD_RESPONSE)?;
        let mut ready = false;
        for _ in 0..SD_INIT_TRIES {
            self.command(55, 0, CMD_RESPONSE)?;
            if self.command(41, SD_OCR_HIGH_CAPACITY, CMD_RESPONSE)? & OCR_READY != 0 {
                ready = true;
                break;
            }
        }
        if !ready {
            return Err(Error::Timeout);
        }
        self.command(2, 0, CMD_RESPONSE | CMD_LONG)?;
        // La carte choisit elle-même son adresse et la renvoie dans sa réponse.
        let rca = self.command(3, 0, CMD_RESPONSE)? & 0xFFFF_0000;
        self.go_fast()?;
        self.command(7, rca, CMD_RESPONSE)?;
        self.command(16, SECTOR as u32, CMD_RESPONSE)?;
        Ok(())
    }

    /// Écrit un secteur de 512 octets.
    pub fn write(&self, lba: u32, data: &[u8; SECTOR]) -> Result<(), Error> {
        let b = self.base;
        reg::write(b + BLKSIZ, SECTOR as u32);
        reg::write(b + BYTCNT, SECTOR as u32);
        self.command(24, lba, CMD_RESPONSE | CMD_DATA | CMD_WRITE)?;
        for w in data.chunks_exact(4) {
            // La FIFO est plus petite qu'un secteur : on suit le rythme de la carte.
            for _ in 0..POLL_LIMIT {
                if reg::read(b + STATUS) & STATUS_FIFO_FULL == 0 {
                    break;
                }
            }
            reg::write(b + FIFO, u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
        }
        for _ in 0..POLL_LIMIT {
            if reg::read(b + RINTSTS) & INT_DATA_OVER != 0 {
                return Ok(());
            }
        }
        Err(Error::Timeout)
    }

    /// Lit un secteur de 512 octets.
    pub fn read(&self, lba: u32, out: &mut [u8; SECTOR]) -> Result<(), Error> {
        let b = self.base;
        reg::write(b + BLKSIZ, SECTOR as u32);
        reg::write(b + BYTCNT, SECTOR as u32);
        self.command(17, lba, CMD_RESPONSE | CMD_DATA)?;
        let mut done = 0;
        for _ in 0..POLL_LIMIT {
            let waiting = reg::read(b + STATUS) >> FIFO_COUNT_SHIFT & FIFO_COUNT_MASK;
            for _ in 0..waiting {
                let w = reg::read(b + FIFO);
                if done < SECTOR {
                    out[done..done + 4].copy_from_slice(&w.to_le_bytes());
                    done += 4;
                }
            }
            if done == SECTOR {
                return Ok(());
            }
        }
        Err(Error::Timeout)
    }
}
