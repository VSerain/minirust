//! Sortie audio I2S1, vers les DAC.
//!
//! Format : un mot de 32 bits par voie, le son occupant les bits de poids fort.
//! Un échantillon 16 bits s'écrit donc `(valeur as u32) << 16`, gauche puis droite.
//!
//! La fréquence d'échantillonnage vient d'une PLL audio dédiée :
//! `fs = PLL / 5 / 4 / 64`. Par exemple 56 448 kHz donnent 44,1 kHz.
use crate::{dma, interrupts, reg};

/// Lectures avant de renoncer à attendre la remise à zéro de l'I2S.
const CLEAR_POLL_LIMIT: u32 = 100_000;
const BASE: u32 = 0x4003_0000;
const TXCR: u32 = BASE;
const RXCR: u32 = BASE + 0x04;
const CKR: u32 = BASE + 0x08;
const DMACR: u32 = BASE + 0x10;
const FIFO_LEVELS: u32 = BASE + 0x14;
const FIFO_LEVELS_VALUE: u32 = 0x01F0_0100;
const XFER: u32 = BASE + 0x1C;
const CLR: u32 = BASE + 0x20;
const TXDR: u32 = BASE + 0x24;
const FORMAT_32_BIT: u32 = 0x401F;
const CKR_256FS: u32 = 0x0003_3F3F;
const CKR_128FS: u32 = 0x0001_3F3F;
const DMA_TX: u32 = 0x110;
const CLEAR_TX: u32 = 1;
const START_TX: u32 = 1;

const ACODEC_PLL: u32 = 0x4009_0200;
const PLL_STOPPED: u32 = 0x10;
const PLL_RUNNING: u32 = 0x14;
const PLL_LOAD: u32 = 4;
const PLL_SETTLE_MS: u32 = 5;
const CRU_I2S: u32 = 0x4018_0020;
/// Reset de l'I2S dans le CRU (écriture masquée, bit 4), relevé sur l'origine.
const I2S_RESET: u32 = 0x4018_00C0;
const I2S_RESET_ON: u32 = 0x0010_0010;
const CRU_DIVIDER_5: u32 = 0x007F_0004;

/// Canal et handshake du DMA vers l'I2S, ceux de l'origine.
const DMA_CHANNEL: u32 = 5;
const DMA_HANDSHAKE_I2S_TX: u32 = 2;

/// Écritures de l'origine au lancement d'un morceau, avant la PLL audio (28,31 s dans le
/// parcours de lecture) : horloges de l'I2S et de son DMA, source de l'horloge I2S, reset
/// de l'I2S. L'émulateur ignore horloges et resets : sans elles, le son n'y manquait pas.
const POWER_UP: &[(u32, u32)] = &[
    (0x4018_0080, 0x4000_0000),
    (0x4018_00A4, 0x0040_0000),
    (0x4018_0010, 0x0020_0020),
    (CRU_I2S, 0x8000_8000),
    (CRU_I2S, CRU_DIVIDER_5),
    (CRU_I2S, 0x0300_0000),
    (CRU_I2S, 0x1000_0000),
    (0x4018_0084, 0x0001_0000),
    (0x4018_0084, 0x0004_0000),
    (0x4018_0084, 0x0008_0000),
    (0x4018_00A0, 0x0004_0000),
    (0x4018_00C0, 0x0010_0010),
    (0x4018_00C0, 0x0010_0000),
];

/// Programme la PLL audio, avec les valeurs des tables du firmware d'origine.
fn set_pll(a: u32, b: u32, c: u32, d: u32) {
    reg::write(ACODEC_PLL, PLL_STOPPED);
    reg::write(ACODEC_PLL + 0x14, PLL_LOAD);
    reg::write(ACODEC_PLL + 0x04, a);
    reg::write(ACODEC_PLL + 0x08, b);
    reg::write(ACODEC_PLL + 0x0C, c);
    reg::modify(ACODEC_PLL + 0x10, |v| (v & !0xF0) | d << 4);
    reg::write(ACODEC_PLL + 0x14, PLL_LOAD);
    reg::write(ACODEC_PLL + 0x14, 0);
    // L'origine laisse la PLL se stabiliser avant d'en sortir l'horloge (`0x03051B9C`,
    // attente de 5 ms). Sans cela, sur le vrai lecteur, le premier morceau après l'allumage
    // grésillait du début à la fin, et le suivant était propre : partie de l'arrêt, la PLL
    // donnait une horloge instable aux DAC au moment où on les règle.
    crate::clock::delay_ms(PLL_SETTLE_MS);
    reg::write(ACODEC_PLL, PLL_RUNNING);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Rate {
    Hz44100,
    Hz48000,
    Hz88200,
    Hz96000,
    Hz176400,
    Hz192000,
}

impl Rate {
    /// Numéro de la fréquence pour les DAC.
    pub fn dac_code(self) -> u8 {
        match self {
            Rate::Hz44100 => 1,
            Rate::Hz48000 => 2,
            Rate::Hz88200 => 3,
            Rate::Hz96000 => 4,
            Rate::Hz176400 => 5,
            Rate::Hz192000 => 6,
        }
    }
}

/// Prépare la sortie pour la fréquence `rate`.
pub fn start(rate: Rate) {
    for (address, value) in POWER_UP {
        reg::write(*address, *value);
    }
    reg::write(XFER, 0);
    reg::write(CLR, CLEAR_TX);
    // Borné : une I2S qui ne répond pas donnera du silence, pas un lecteur figé.
    for _ in 0..CLEAR_POLL_LIMIT {
        if reg::read(CLR) & CLEAR_TX == 0 {
            break;
        }
    }
    reg::write(TXCR, FORMAT_32_BIT);
    reg::write(RXCR, FORMAT_32_BIT);
    match rate {
        Rate::Hz44100 | Rate::Hz88200 => set_pll(6, 0x24, 0x19, 3),
        Rate::Hz48000 => set_pll(0, 0x30, 0x19, 0xA),
        Rate::Hz96000 | Rate::Hz192000 => set_pll(0, 0x30, 0x19, 9),
        Rate::Hz176400 => set_pll(4, 0x49, 0x19, 3),
    }
    reg::write(CRU_I2S, CRU_DIVIDER_5);
    let doubled = matches!(rate, Rate::Hz88200 | Rate::Hz176400 | Rate::Hz192000);
    reg::write(CKR, if doubled { CKR_128FS } else { CKR_256FS });
    reg::write(FIFO_LEVELS, FIFO_LEVELS_VALUE);
    reg::write(DMACR, DMA_TX);
    reg::write(XFER, START_TX);
}

/// Arrête l'I2S et met son bloc en reset, la PLL audio restant en marche : ce que fait
/// l'origine après ~67 ms d'horloge à vide, à la mise en route des DAC, avant de relancer
/// l'I2S pour le premier morceau (`start`).
pub fn pause_clock() {
    reg::write(XFER, 0);
    reg::write(I2S_RESET, I2S_RESET_ON);
}

/// Lance la lecture d'un tampon (deux mots par trame stéréo). Revient tout de suite, le DMA travaille seul.
pub fn play(samples: &[u32]) {
    dma::to_peripheral(DMA_CHANNEL, samples.as_ptr(), TXDR, samples.len() as u32, DMA_HANDSHAKE_I2S_TX);
}

static mut ON_FINISHED: Option<fn()> = None;

/// Appelle `action` sous interruption à la fin de chaque `play`. C'est là qu'il faut lancer
/// le bloc suivant : il part sans attendre que le reste du firmware s'en occupe.
pub fn on_finished(action: fn()) {
    unsafe { core::ptr::write_volatile(core::ptr::addr_of_mut!(ON_FINISHED), Some(action)) };
    dma::notify(DMA_CHANNEL);
    interrupts::enable(interrupts::IRQ_DMA);
}

/// Interruption du DMA.
pub(crate) unsafe extern "C" fn on_dma() {
    interrupts::DMA_COUNT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    dma::acknowledge(DMA_CHANNEL);
    // Garde-fou : une interruption reçue alors que le canal tourne encore (ligne pas encore
    // retombée, par exemple) ne doit pas libérer le bloc en cours de lecture.
    if dma::is_running(DMA_CHANNEL) {
        return;
    }
    if let Some(action) = core::ptr::read_volatile(core::ptr::addr_of!(ON_FINISHED)) {
        action();
    }
}
