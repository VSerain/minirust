//! Date et heure. Le lecteur compte le temps depuis son démarrage, à partir de l'heure
//! enregistrée à la dernière extinction.
use echo_sdk::clock;

const SECONDS_PER_DAY: u32 = 86_400;
const FIRST_YEAR: u16 = 2000;
/// Le 1er janvier 2000 était un samedi.
const FIRST_WEEKDAY: u32 = 6;
const MILLISECONDS: u32 = 1000;

/// Secondes depuis le 1er janvier 2000 à l'heure par défaut : 1er janvier 2026, 12 h.
pub const DEFAULT_SECONDS: u32 = 820_584_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DateTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

fn is_leap(year: u16) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// Nombre de jours d'un mois, de 1 à 12.
pub fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn days_in_year(year: u16) -> u32 {
    if is_leap(year) {
        366
    } else {
        365
    }
}

impl DateTime {
    pub fn from_seconds(seconds: u32) -> DateTime {
        let mut days = seconds / SECONDS_PER_DAY;
        let rest = seconds % SECONDS_PER_DAY;
        let mut year = FIRST_YEAR;
        while days >= days_in_year(year) {
            days -= days_in_year(year);
            year += 1;
        }
        let mut month = 1;
        while days >= days_in_month(year, month) as u32 {
            days -= days_in_month(year, month) as u32;
            month += 1;
        }
        DateTime {
            year,
            month,
            day: days as u8 + 1,
            hour: (rest / 3600) as u8,
            minute: (rest / 60 % 60) as u8,
            second: (rest % 60) as u8,
        }
    }

    pub fn to_seconds(self) -> u32 {
        let years: u32 = (FIRST_YEAR..self.year).map(days_in_year).sum();
        let months: u32 = (1..self.month).map(|month| days_in_month(self.year, month) as u32).sum();
        let days = years + months + self.day as u32 - 1;
        days * SECONDS_PER_DAY + self.hour as u32 * 3600 + self.minute as u32 * 60 + self.second as u32
    }

    /// Jour de la semaine : 0 pour dimanche.
    pub fn weekday(self) -> u32 {
        (self.to_seconds() / SECONDS_PER_DAY + FIRST_WEEKDAY) % 7
    }
}

/// L'heure qui passe.
pub struct WallClock {
    seconds: u32,
    /// Moment du lecteur où `seconds` était juste.
    since_ms: u32,
}

impl WallClock {
    pub fn new(seconds: u32) -> WallClock {
        WallClock { seconds, since_ms: clock::now_ms() }
    }

    pub fn seconds(&self) -> u32 {
        self.seconds + clock::now_ms().wrapping_sub(self.since_ms) / MILLISECONDS
    }

    pub fn now(&self) -> DateTime {
        DateTime::from_seconds(self.seconds())
    }

    pub fn set(&mut self, seconds: u32) {
        *self = WallClock::new(seconds);
    }
}
