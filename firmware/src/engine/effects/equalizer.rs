//! Égaliseur logiciel.
//!
//! Chaque préréglage est une suite de filtres en cloche, modélisée sur la réponse
//! mesurée du firmware d'origine, et un gain de sortie qui évite la saturation.
//! Comme l'original, il n'agit que sur le son 16 bits : le 24 bits passe intact.
//!
//! La dernière option, « Personnalisé », règle cinq bandes de -10 à +10 dB. Chaque bande
//! est un filtre en cloche pris dans une table, un par pas de 1 dB : le firmware d'origine
//! les enchaîne de la même façon, derrière un gain fixe de 3/8.
use super::custom_eq_tables::{self as custom, Table, BANDS, MAX_DB};
use super::eq_tables::{Section, FRACTION, PRESETS_44100, PRESETS_48000, PRESETS_96000, SECTIONS};

const CHANNELS: usize = 2;
const WORK_SHIFT: u32 = 8;
const GAIN_SHIFT: u32 = 8;

/// Mémoire d'un filtre : deux entrées et deux sorties passées.
#[derive(Clone, Copy, Default)]
struct History {
    x1: i32,
    x2: i32,
    y1: i32,
    y2: i32,
}

/// Option du menu qui ouvre l'égaliseur personnalisé : la dernière.
pub const CUSTOM: usize = 7;
/// Filtre neutre : la sortie recopie l'entrée.
const PASS: Section = [1 << FRACTION, 0, 0, 0, 0];

// Les deux sortes de réglages passent par les mêmes filtres.
const _: () = assert!(BANDS == SECTIONS);

pub struct Equalizer {
    /// Gain de sortie, en 1/256.
    gain: i32,
    sections: [Section; SECTIONS],
    history: [[History; SECTIONS]; CHANNELS],
}

impl Equalizer {
    /// `choice` est la valeur du menu : 0 désactive, puis un préréglage par ligne, puis
    /// l'égaliseur personnalisé, réglé par `bands` en dB.
    pub fn new(choice: usize, hertz: u32, bands: &[i8; BANDS]) -> Option<Equalizer> {
        let (presets, table): (&[(i32, [Section; SECTIONS])], &Table) = match hertz {
            44_100 => (&PRESETS_44100, &custom::CUSTOM_44100),
            48_000 => (&PRESETS_48000, &custom::CUSTOM_48000),
            96_000 => (&PRESETS_96000, &custom::CUSTOM_96000),
            _ => return None,
        };
        let (gain, sections) = if choice == CUSTOM {
            let mut sections = [PASS; SECTIONS];
            for ((section, filters), &db) in sections.iter_mut().zip(table.iter()).zip(bands.iter()) {
                // Une bande à 0 dB ne change rien : un filtre neutre évite ses arrondis.
                if db != 0 {
                    *section = filters[(db.clamp(-MAX_DB, MAX_DB) + MAX_DB) as usize];
                }
            }
            (custom::GAIN, sections)
        } else {
            *presets.get(choice.checked_sub(1)?)?
        };
        Some(Equalizer { gain, sections, history: Default::default() })
    }

    /// Filtre un échantillon 16 bits de la voie `channel`.
    #[inline]
    pub fn process(&mut self, channel: usize, sample: i32) -> i32 {
        let mut value = sample << WORK_SHIFT;
        for (section, h) in self.sections.iter().zip(self.history[channel].iter_mut()) {
            let [b0, b1, b2, a1, a2] = *section;
            let sum = b0 as i64 * value as i64 + b1 as i64 * h.x1 as i64 + b2 as i64 * h.x2 as i64
                - a1 as i64 * h.y1 as i64
                - a2 as i64 * h.y2 as i64;
            let out = (sum >> FRACTION) as i32;
            h.x2 = h.x1;
            h.x1 = value;
            h.y2 = h.y1;
            h.y1 = out;
            value = out;
        }
        self.output(value)
    }

    /// Gain de sortie, retour à 16 bits et écrêtage.
    #[inline(always)]
    fn output(&self, value: i32) -> i32 {
        let scaled = (value as i64 * self.gain as i64) >> (GAIN_SHIFT + WORK_SHIFT);
        scaled.clamp(i16::MIN as i64, i16::MAX as i64) as i32
    }

    /// Filtre des trames 16 bits stéréo (gauche dans les 16 bits du bas) et les écrit au format
    /// de l'anneau (un mot par voie, le son dans les 16 bits du haut). Même résultat que
    /// `process` trame par trame, au bit près, mais filtre après filtre sur tout le bloc : les
    /// coefficients et la mémoire d'un filtre restent dans les registres. Appelé échantillon par
    /// échantillon, l'égaliseur prenait ~27 % du cœur 0 à 232 MHz (vrai lecteur, 48 kHz).
    /// Seul le cœur 1 s'en sert.
    #[allow(dead_code)]
    pub fn process_frames(&mut self, frames: &[u32], out: &mut [u32]) {
        let mut work = [0i32; BLOCK];
        for (frames, out) in frames.chunks(BLOCK).zip(out.chunks_mut(2 * BLOCK)) {
            let work = &mut work[..frames.len()];
            for channel in 0..CHANNELS {
                let shift = 16 * channel as u32;
                for (value, &frame) in work.iter_mut().zip(frames) {
                    *value = ((frame >> shift) as i16 as i32) << WORK_SHIFT;
                }
                for (section, history) in self.sections.iter().zip(self.history[channel].iter_mut()) {
                    filter(section, history, work);
                }
                for (pair, &value) in out.chunks_exact_mut(2).zip(work.iter()) {
                    pair[channel] = (self.output(value) as u32) << 16;
                }
            }
        }
    }
}

impl Equalizer {
    /// Gain et filtres : ce que le cœur 0 envoie au cœur 1, qui n'a pas les tables.
    pub fn parts(&self) -> (i32, [Section; SECTIONS]) {
        (self.gain, self.sections)
    }

    /// Égaliseur fait de `parts`, mémoire des filtres à zéro (côté cœur 1).
    #[allow(dead_code)]
    pub fn from_parts(gain: i32, sections: [Section; SECTIONS]) -> Equalizer {
        Equalizer { gain, sections, history: Default::default() }
    }
}

/// Trames filtrées d'un coup : 512 octets de pile par voie.
#[allow(dead_code)]
const BLOCK: usize = 128;

/// Un filtre en cloche sur tout un bloc, mémoire en registres.
#[inline(always)]
#[allow(dead_code)]
fn filter(section: &Section, history: &mut History, samples: &mut [i32]) {
    let [b0, b1, b2, a1, a2] = *section;
    // Rétroaction en additions : les cinq produits s'accumulent avec la même instruction
    // (`SMULL` puis `SMLAL`). Même somme en 64 bits, donc même son au bit près.
    let (minus_a1, minus_a2) = (-(a1 as i64), -(a2 as i64));
    let History { mut x1, mut x2, mut y1, mut y2 } = *history;
    for sample in samples.iter_mut() {
        let value = *sample;
        // Produits 32 × 32 → 64 bits. Des coefficients gardés en 64 bits doublaient les
        // registres et rendaient l'égaliseur plus lent encore.
        let sum = b0 as i64 * value as i64
            + b1 as i64 * x1 as i64
            + b2 as i64 * x2 as i64
            + minus_a1 * y1 as i64
            + minus_a2 * y2 as i64;
        let out = (sum >> FRACTION) as i32;
        x2 = x1;
        x1 = value;
        y2 = y1;
        y1 = out;
        *sample = out;
    }
    *history = History { x1, x2, y1, y2 };
}
