//! Entrée de la chaîne audio : les sources y déposent leur son, l'égaliseur l'y traite,
//! et il repart vers l'anneau au format de la sortie.
use super::ring::Ring;
use crate::engine::effects::equalizer::Equalizer;

const SHIFT_16_BITS: u32 = 16;
const SHIFT_24_BITS: u32 = 8;

#[derive(Default)]
pub struct Sink {
    pub ring: Ring,
    equalizer: Option<Equalizer>,
}

impl Sink {
    pub fn set_equalizer(&mut self, equalizer: Option<Equalizer>) {
        self.equalizer = equalizer;
    }

    pub fn free_frames(&self) -> usize {
        self.ring.free() / 2
    }

    /// Trames que l'anneau peut tenir en tout.
    pub fn capacity_frames(&self) -> usize {
        self.ring.capacity() / 2
    }

    /// Dépose une trame 16 bits, à condition qu'il reste de la place.
    #[inline]
    pub fn push_16(&mut self, left: i16, right: i16) {
        let (mut left, mut right) = (left as i32, right as i32);
        if let Some(equalizer) = &mut self.equalizer {
            left = equalizer.process(0, left);
            right = equalizer.process(1, right);
        }
        self.ring.push((left as u32) << SHIFT_16_BITS);
        self.ring.push((right as u32) << SHIFT_16_BITS);
    }

    /// Dépose une trame 24 bits, sans égaliseur.
    #[inline]
    pub fn push_24(&mut self, left: u32, right: u32) {
        self.ring.push(left << SHIFT_24_BITS);
        self.ring.push(right << SHIFT_24_BITS);
    }
}
