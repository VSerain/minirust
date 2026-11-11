//! Horloge temps réel, sur I2C1 à l'adresse `0x51` : une puce de type PCF8563, que le
//! firmware d'origine lit au démarrage. Elle garde l'heure lecteur éteint.
//!
//! Registres en BCD à partir de `0x02` : secondes (bit 7 : heure perdue, par exemple
//! après une batterie vide), minutes, heures, jour, jour de la semaine (0 = dimanche),
//! mois (bit 7 : siècle suivant), année dans le siècle.
use crate::i2c::{self, Error, I2C1};

/// Adresse sur 8 bits, bit de lecture à 0.
const ADDRESS: u8 = 0xA2;
const CONTROL: u8 = 0x00;
const SECONDS: u8 = 0x02;
const TIME_BYTES: usize = 7;
/// Bit 7 des secondes : la puce a perdu l'heure.
const TIME_LOST: u8 = 0x80;
const CENTURY: u8 = 0x80;

/// Une date et une heure, telles que la puce les garde.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Time {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    /// 0 pour dimanche.
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

fn from_bcd(v: u8) -> u8 {
    (v >> 4) * 10 + (v & 0xF)
}

fn bcd(v: u8) -> u8 {
    v / 10 * 16 + v % 10
}

/// Relie le bus de l'horloge et la remet en marche (premier registre de contrôle à zéro),
/// comme l'origine à chaque démarrage. À appeler une fois.
pub fn init() -> Result<(), Error> {
    i2c::setup_i2c1();
    run()
}

fn run() -> Result<(), Error> {
    i2c::write(I2C1, ADDRESS, &[CONTROL, 0])
}

/// L'heure de la puce. `Ok(None)` si elle l'a perdue : il faudra la régler.
pub fn read() -> Result<Option<Time>, Error> {
    let mut r = [0u8; TIME_BYTES];
    i2c::read_register(I2C1, ADDRESS, SECONDS, &mut r)?;
    if r[0] & TIME_LOST != 0 {
        return Ok(None);
    }
    let century = if r[5] & CENTURY != 0 { 2100 } else { 2000 };
    Ok(Some(Time {
        second: from_bcd(r[0] & 0x7F),
        minute: from_bcd(r[1] & 0x7F),
        hour: from_bcd(r[2] & 0x3F),
        day: from_bcd(r[3] & 0x3F),
        weekday: r[4] & 0x07,
        month: from_bcd(r[5] & 0x1F),
        year: century + from_bcd(r[6]) as u16,
    }))
}

/// Règle la puce, et la remet en marche si elle était arrêtée.
pub fn write(time: Time) -> Result<(), Error> {
    let century = if time.year >= 2100 { CENTURY } else { 0 };
    let year = (time.year % 100) as u8;
    run()?;
    i2c::write(
        I2C1,
        ADDRESS,
        &[SECONDS, bcd(time.second), bcd(time.minute), bcd(time.hour), bcd(time.day), time.weekday, bcd(time.month) | century, bcd(year)],
    )
}
