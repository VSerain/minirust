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
        let scaled = (value as i64 * self.gain as i64) >> (GAIN_SHIFT + WORK_SHIFT);
        scaled.clamp(i16::MIN as i64, i16::MAX as i64) as i32
    }
}
