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

    /// Dépose des trames 16 bits stéréo, chacune un mot (gauche dans les 16 bits du bas),
    /// à condition qu'il reste la place. Même résultat que `push_16` trame par trame, en
    /// remplissant l'anneau par blocs. Rend le nombre de trames déposées.
    pub fn push_16_frames(&mut self, frames: &[u32]) -> usize {
        let mut done = 0;
        while done < frames.len() {
            let spare = self.ring.spare();
            let count = (spare.len() / 2).min(frames.len() - done);
            if count == 0 {
                break;
            }
            let out = &mut spare[..count * 2];
            let input = &frames[done..done + count];
            match &mut self.equalizer {
                None => {
                    for (pair, &frame) in out.chunks_exact_mut(2).zip(input) {
                        pair[0] = frame << SHIFT_16_BITS;
                        pair[1] = frame & 0xFFFF_0000;
                    }
                }
                Some(equalizer) => {
                    for (pair, &frame) in out.chunks_exact_mut(2).zip(input) {
                        let left = equalizer.process(0, frame as i16 as i32);
                        let right = equalizer.process(1, (frame >> 16) as i16 as i32);
                        pair[0] = (left as u32) << SHIFT_16_BITS;
                        pair[1] = (right as u32) << SHIFT_16_BITS;
                    }
                }
            }
            self.ring.commit(count * 2);
            done += count;
        }
        done
    }

    /// Dépose une trame 24 bits, sans égaliseur.
    #[inline]
    pub fn push_24(&mut self, left: u32, right: u32) {
        self.ring.push(left << SHIFT_24_BITS);
        self.ring.push(right << SHIFT_24_BITS);
    }
}
