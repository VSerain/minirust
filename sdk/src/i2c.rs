//! Bus I2C (contrôleur Rockchip), en attente active.
//!
//! L'I2C relie le SoC aux composants lents, ici les deux DAC. Un échange suit
//! toujours le même ordre : condition START, adresse du composant, données, STOP.
//! Le contrôleur signale chaque étape dans le registre IPD, qu'on surveille.
use crate::reg;

pub const I2C0: u32 = 0x4004_0000;
const CON: u32 = 0x00;
const CLOCK_DIVIDER: u32 = 0x04;
const I2C0_DIVIDER: u32 = 0x0008_0007;
const CRU_GATES: u32 = 0x4018_00A0;
const I2C0_CLOCK_ON: u32 = 0x0008_0000;
const CRU_RESET: u32 = 0x4018_00C4;
const I2C0_RESET_ON: u32 = 0x0400_0400;
const I2C0_RESET_OFF: u32 = 0x0400_0000;
const GRF_I2C0_SELECT: u32 = 0x5001_00BC;
const GRF_I2C0_VALUE: u32 = 0x200F_0008;
const GRF_I2C0_PINS: u32 = 0x5001_0044;
const GRF_I2C0_SDA: u32 = 0x0030_0010;
const GRF_I2C0_SCL: u32 = 0x00C0_0040;
const MRXADDR: u32 = 0x08;
const MTXCNT: u32 = 0x10;
const MRXCNT: u32 = 0x14;
const IPD: u32 = 0x1C;
const TXDATA: u32 = 0x100;
const RXDATA: u32 = 0x200;

const ENABLE: u32 = 0x01;
const MODE_RECEIVE: u32 = 0x02;
const START: u32 = 0x08;
const STOP: u32 = 0x10;
const TX_DONE: u32 = 0x04;
const RX_DONE: u32 = 0x08;
const START_DONE: u32 = 0x10;
const STOP_DONE: u32 = 0x20;
const NAK: u32 = 0x40;
const ALL_PENDING: u32 = 0x7F;
const POLL_LIMIT: u32 = 200_000;
const MAX_BYTES: usize = 32;
const ADDRESS_VALID: u32 = 1 << 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Nak,
    Timeout,
}

/// Relie I2C0 à ses broches et règle son horloge, comme le firmware d'origine.
pub fn setup_i2c0() {
    reg::write(CRU_GATES, I2C0_CLOCK_ON);
    reg::write(CRU_RESET, I2C0_RESET_ON);
    reg::write(CRU_RESET, I2C0_RESET_OFF);
    reg::write(GRF_I2C0_SELECT, GRF_I2C0_VALUE);
    reg::write(GRF_I2C0_PINS, GRF_I2C0_SDA);
    reg::write(GRF_I2C0_PINS, GRF_I2C0_SCL);
    reg::write(I2C0 + CLOCK_DIVIDER, I2C0_DIVIDER);
}

fn wait(base: u32, bits: u32) -> Result<(), Error> {
    for _ in 0..POLL_LIMIT {
        let pending = reg::read(base + IPD);
        if pending & NAK != 0 {
            reg::write(base + IPD, ALL_PENDING);
            return Err(Error::Nak);
        }
        if pending & bits != 0 {
            reg::write(base + IPD, bits);
            return Ok(());
        }
    }
    Err(Error::Timeout)
}

fn begin(base: u32, mode: u32) -> Result<(), Error> {
    reg::write(base + IPD, ALL_PENDING);
    reg::write(base + CON, ENABLE | mode | START);
    wait(base, START_DONE)
}

fn end(base: u32) -> Result<(), Error> {
    reg::write(base + CON, ENABLE | STOP);
    wait(base, STOP_DONE)
}

/// Envoie `bytes` au composant d'adresse `address` (adresse 8 bits, bit de lecture à 0).
pub fn write(base: u32, address: u8, bytes: &[u8]) -> Result<(), Error> {
    begin(base, 0)?;
    let mut words = [0u32; 8];
    words[0] = address as u32;
    for (i, b) in bytes.iter().enumerate().take(MAX_BYTES - 1) {
        let n = i + 1;
        words[n / 4] |= (*b as u32) << ((n % 4) * 8);
    }
    for (i, w) in words.iter().enumerate() {
        reg::write(base + TXDATA + 4 * i as u32, *w);
    }
    reg::write(base + MTXCNT, bytes.len() as u32 + 1);
    wait(base, TX_DONE)?;
    end(base)
}

/// Lit dans `out` depuis le composant d'adresse `address`.
pub fn read(base: u32, address: u8, out: &mut [u8]) -> Result<(), Error> {
    begin(base, MODE_RECEIVE)?;
    reg::write(base + MRXADDR, address as u32 | 1 | ADDRESS_VALID);
    reg::write(base + MRXCNT, out.len() as u32);
    wait(base, RX_DONE)?;
    for (i, b) in out.iter_mut().enumerate() {
        *b = (reg::read(base + RXDATA + 4 * (i as u32 / 4)) >> ((i % 4) * 8)) as u8;
    }
    end(base)
}
