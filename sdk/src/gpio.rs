//! Broches d'entrée/sortie : trois ports de 32 broches.
//!
//! Une broche se règle en entrée (on lit un niveau) ou en sortie (on l'impose).
//! Exemple : `Pin::new(2, 5)` est la broche 5 du port 2, celle du bouton marche.
use crate::reg;

const BASES: [u32; 3] = [0x4016_0000, 0x4017_0000, 0x5003_0000];
const DATA: u32 = 0x00;
const DIRECTION: u32 = 0x04;
const INPUT_LEVEL: u32 = 0x50;

#[derive(Clone, Copy)]
pub struct Pin {
    pub port: u8,
    pub number: u8,
}

impl Pin {
    pub const fn new(port: u8, number: u8) -> Pin {
        Pin { port, number }
    }

    fn base(self) -> u32 {
        BASES[self.port as usize]
    }

    fn mask(self) -> u32 {
        1 << self.number
    }

    pub fn input(self) {
        reg::modify(self.base() + DIRECTION, |d| d & !self.mask());
    }

    pub fn output(self, high: bool) {
        self.set(high);
        reg::modify(self.base() + DIRECTION, |d| d | self.mask());
    }

    pub fn set(self, high: bool) {
        reg::modify(self.base() + DATA, |d| if high { d | self.mask() } else { d & !self.mask() });
    }

    pub fn is_high(self) -> bool {
        reg::read(self.base() + INPUT_LEVEL) & self.mask() != 0
    }
}
