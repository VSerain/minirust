//! Programme du cœur 1 : décodage et traitement du son, à la place des décodeurs d'origine.
//!
//! Il parle notre propre échange avec le cœur 0 (`core1_api`, `docs/MOTEURS.md` §11) : une
//! mémoire partagée avec l'anneau du son, le tampon du fichier, les commandes et l'état. La
//! mailbox ne sert plus qu'à annoncer « prêt » au démarrage.
//!
//! Petit moteur d'exécution propre à ce cœur : une boucle qui prend les commandes, puis, s'il y
//! a de la place dans l'anneau, décode un bloc, le passe dans l'égaliseur et l'y écrit. Sans
//! rien à faire, il dort (`sleep_until`) jusqu'au réveil par le cœur 0.
#![no_std]
#![no_main]

mod alloc;
mod file;
mod flac;
mod mailbox;
mod mp3;
mod wav;

/// L'échange avec le cœur 0, le même fichier des deux côtés.
#[path = "../../src/engine/codecs/core1_api.rs"]
mod api;

/// L'égaliseur du cœur 0, le même fichier : le son reste identique au bit près.
mod effects;

use effects::equalizer::Equalizer;

use mailbox::Channel;

/// Annonce au cœur 0 que le programme tourne (comme les décodeurs d'origine).
const READY: u32 = 1;
const SECTIONS: usize = 5;
/// Un décodage rend au plus 1152 trames (MP3, WAV, FLAC par tranches) : il faut cette place dans l'anneau.
const BLOCK_WORDS: u32 = 2 * 1152;
const SHIFT_16_BITS: u32 = 16;
const SHIFT_24_BITS: u32 = 8;

/// SysTick du cœur, propre à chaque cœur : il mesure la charge, et réveille le cœur à
/// chaque tour au cas où un réveil du cœur 0 manquerait. Le RKnano n'a pas le compteur
/// de cycles du DWT (son `DWT_CTRL` vaut 0x4F000000, `NOCYCCNT` levé). SysTick compte à
/// rebours sur 24 bits à la vitesse du cœur, sans interruption : il fait le tour en un peu
/// plus de 0,1 s à 144 MHz, et `cycles` doit donc être appelé plus souvent (chaque tour de
/// boucle, et autour de chaque décodage).
const SYST_CSR: u32 = 0xE000_E010;
const SYST_RVR: u32 = 0xE000_E014;
const SYST_CVR: u32 = 0xE000_E018;
/// Horloge du cœur, compteur lancé, interruption à chaque tour (jamais prise : interruptions
/// masquées, elle ne fait que sortir de `wfi`).
const SYST_CORE_CLOCK_ENABLE: u32 = 0b111;
/// Interruptions en attente : SysTick (`ICSR`), mailbox (`NVIC`).
const SCB_ICSR: u32 = 0xE000_ED04;
const PENDSTCLR: u32 = 1 << 25;
const NVIC_ISER0: u32 = 0xE000_E100;
const NVIC_ICPR0: u32 = 0xE000_E280;
const NVIC_ISPR0: u32 = 0xE000_E200;
/// Mailbox, canal 0 vers le cœur 1 : IRQ 9.
const MAILBOX_IRQ: u32 = 1 << 9;
const SYST_MASK: u32 = 0xFF_FFFF;

/// Dernière valeur lue de SysTick, et cycles cumulés.
static mut SYST_LAST: u32 = 0;
static mut CYCLES: u32 = 0;

/// Cycles du cœur depuis `start_cycle_counter`, sur 32 bits (ils reviennent à zéro).
fn cycles() -> u32 {
    unsafe {
        let now = core::ptr::read_volatile(SYST_CVR as *const u32) & SYST_MASK;
        let last = core::ptr::replace(core::ptr::addr_of_mut!(SYST_LAST), now);
        let total = &mut *core::ptr::addr_of_mut!(CYCLES);
        *total = total.wrapping_add(last.wrapping_sub(now) & SYST_MASK);
        *total
    }
}

fn start_cycle_counter() {
    unsafe {
        core::ptr::write_volatile(SYST_CSR as *mut u32, 0);
        core::ptr::write_volatile(SYST_RVR as *mut u32, SYST_MASK);
        core::ptr::write_volatile(SYST_CVR as *mut u32, 0);
        core::ptr::write_volatile(SYST_CSR as *mut u32, SYST_CORE_CLOCK_ENABLE);
        SYST_LAST = core::ptr::read_volatile(SYST_CVR as *const u32) & SYST_MASK;
    }
}

/// Dort jusqu'à ce que `ready` soit vrai, ou au plus un tour de SysTick. Le cœur 0 voit
/// `W_SLEEPING` et réveille le cœur par la mailbox après avoir changé ce que `ready` lit :
/// s'il le fait entre la vérification et `wfi`, l'interruption reste en attente et `wfi`
/// rend la main aussitôt.
pub fn sleep_until(ready: impl Fn() -> bool) {
    mailbox::clear();
    unsafe {
        core::ptr::write_volatile(NVIC_ICPR0 as *mut u32, MAILBOX_IRQ);
        core::ptr::write_volatile(SCB_ICSR as *mut u32, PENDSTCLR);
    }
    api::set(api::W_SLEEPING, 1);
    api::fence();
    if !ready() {
        unsafe { core::arch::asm!("dsb", "wfi") };
        let by_mailbox = unsafe { core::ptr::read_volatile(NVIC_ISPR0 as *const u32) } & MAILBOX_IRQ != 0;
        let word = if by_mailbox {
            api::W_WAKES_MAILBOX
        } else if ready() {
            api::W_WAKES_TICK
        } else {
            api::W_WAKES_IDLE
        };
        api::set(word, api::get(word).wrapping_add(1));
    }
    api::set(api::W_SLEEPING, 0);
    // Le compteur de 24 bits a pu faire un tour pendant le sommeil.
    cycles();
}

/// Fiche de résultat d'un décodeur : position, durée, débit, bits, fréquence, puis l'adresse
/// du son et son nombre de trames. Le son : 16 bits en un mot par trame (gauche dans les 16
/// bits du bas), ou 24 bits sur trois octets, gauche puis droite.
#[repr(C)]
pub struct Result {
    pub position_ms: u32,
    pub duration_ms: u32,
    pub bitrate: u32,
    pub bits: u32,
    pub hertz: u32,
    reserved: [u32; 2],
    pub samples: u32,
    pub frames: u32,
}

static mut RESULT: Result = Result { position_ms: 0, duration_ms: 0, bitrate: 0, bits: 0, hertz: 0, reserved: [0; 2], samples: 0, frames: 0 };

fn result() -> &'static mut Result {
    unsafe { &mut *core::ptr::addr_of_mut!(RESULT) }
}

/// Décodeurs de ce programme.
enum Decoder {
    Wav(wav::Wav),
    Mp3(mp3::Mp3),
    Flac(flac::Flac),
}

impl Decoder {
    fn open(format: u32, size: u32) -> Option<Decoder> {
        file::seek(0);
        match format {
            api::FORMAT_WAV => wav::Wav::open(size, result()).map(Decoder::Wav),
            api::FORMAT_MP3 => mp3::Mp3::open(size, result()).map(Decoder::Mp3),
            api::FORMAT_FLAC => flac::Flac::open(size, result()).map(Decoder::Flac),
            _ => None,
        }
    }

    fn decode(&mut self) -> bool {
        match self {
            Decoder::Wav(wav) => wav.decode(result()),
            Decoder::Mp3(mp3) => mp3.decode(result()),
            Decoder::Flac(flac) => flac.decode(result()),
        }
    }

    fn seek(&mut self, position_ms: u32) {
        match self {
            Decoder::Wav(wav) => wav.seek(position_ms, result()),
            Decoder::Mp3(mp3) => mp3.seek(position_ms, result()),
            Decoder::Flac(flac) => flac.seek(position_ms, result()),
        }
    }
}

#[repr(C)]
pub struct Vectors {
    stack: *const u8,
    reset: unsafe extern "C" fn() -> !,
}

unsafe impl Sync for Vectors {}

extern "C" {
    static _stack_top: u8;
}

/// Pile et point d'entrée, au tout début du code : le cœur 1 démarre dessus.
#[link_section = ".vectors"]
#[no_mangle]
pub static VECTORS: Vectors = Vectors { stack: unsafe { core::ptr::addr_of!(_stack_top) }, reset };

struct Engine {
    decoder: Option<Decoder>,
    equalizer: Option<Equalizer>,
}

impl Engine {
    /// Prend la commande en attente, s'il y en a une.
    fn command(&mut self) {
        let sequence = api::get(api::W_COMMAND_SEQ);
        if sequence == api::get(api::W_COMMAND_DONE) {
            return;
        }
        api::fence();
        let arg = |i: u32| api::get(api::W_ARGS + i);
        match api::get(api::W_COMMAND) {
            api::OPEN => {
                self.decoder = Decoder::open(arg(0), arg(1));
                let r = result();
                api::set(api::W_HERTZ, r.hertz);
                api::set(api::W_BITS, r.bits);
                api::set(api::W_BITRATE, r.bitrate);
                api::set(api::W_DURATION_MS, r.duration_ms);
                api::set(api::W_PCM_START, api::get(api::W_PCM_WRITE));
                api::set(api::W_STATUS, if self.decoder.is_some() { api::OPENED } else { api::FAILED });
            }
            api::SEEK => {
                if let Some(decoder) = self.decoder.as_mut() {
                    decoder.seek(arg(0));
                    // Un morceau fini repart ; un morceau ouvert attend toujours `PLAY`.
                    if api::get(api::W_STATUS) == api::ENDED {
                        api::set(api::W_STATUS, api::PLAYING);
                    }
                }
                api::set(api::W_PCM_START, api::get(api::W_PCM_WRITE));
            }
            api::EQUALIZER => {
                let word = |i: u32| arg(i) as i32;
                self.equalizer = (arg(0) != 0).then(|| {
                    let sections = core::array::from_fn::<_, SECTIONS, _>(|s| core::array::from_fn(|c| word(2 + 5 * s as u32 + c as u32)));
                    Equalizer::from_parts(word(1), sections)
                });
            }
            api::PLAY => {
                if api::get(api::W_STATUS) == api::OPENED {
                    api::set(api::W_STATUS, api::PLAYING);
                }
            }
            api::STOP => {
                self.decoder = None;
                api::set(api::W_STATUS, api::IDLE);
            }
            api::PARK => {
                api::fence();
                api::set(api::W_COMMAND_DONE, sequence);
                park();
            }
            _ => {}
        }
        api::fence();
        api::set(api::W_COMMAND_DONE, sequence);
    }

    /// Une commande attend.
    fn has_command(&self) -> bool {
        api::get(api::W_COMMAND_SEQ) != api::get(api::W_COMMAND_DONE)
    }

    /// Un morceau joue et l'anneau a la place d'un bloc.
    fn can_work(&self) -> bool {
        let free = api::PCM_WORDS - api::get(api::W_PCM_WRITE).wrapping_sub(api::get(api::W_PCM_READ));
        self.decoder.is_some() && api::get(api::W_STATUS) == api::PLAYING && free >= BLOCK_WORDS
    }

    /// Décode un bloc s'il y a de la place dans l'anneau ; vrai si du travail a été fait.
    fn work(&mut self) -> bool {
        if !self.can_work() {
            return false;
        }
        let write = api::get(api::W_PCM_WRITE);
        let Some(decoder) = self.decoder.as_mut() else { return false };
        // Compté comme travail : le décodage (attente d'octets du fichier comprise), le
        // traitement et l'écriture dans l'anneau.
        let started = cycles();
        if !decoder.decode() {
            api::set(api::W_STATUS, api::ENDED);
            return true;
        }
        let r = result();
        if r.bitrate != 0 {
            api::set(api::W_BITRATE, r.bitrate);
        }
        let frames = r.frames as usize;
        // Écrit en deux fois si l'anneau repasse par le début.
        let start = write % api::PCM_WORDS;
        let first = (frames as u32).min((api::PCM_WORDS - start) / 2) as usize;
        let ring = |at: u32, words: usize| unsafe { core::slice::from_raw_parts_mut((api::PCM_BASE + 4 * at) as *mut u32, words) };
        for (offset, count, at) in [(0, first, start), (first, frames - first, 0)] {
            if count == 0 {
                continue;
            }
            let out = ring(at, 2 * count);
            if r.bits == 16 {
                let input = unsafe { core::slice::from_raw_parts((r.samples as *const u32).add(offset), count) };
                match self.equalizer.as_mut() {
                    Some(equalizer) => equalizer.process_frames(input, out),
                    None => {
                        for (pair, &frame) in out.chunks_exact_mut(2).zip(input) {
                            pair[0] = frame << SHIFT_16_BITS;
                            pair[1] = frame & 0xFFFF_0000;
                        }
                    }
                }
            } else {
                // 24 bits : pas d'égaliseur, comme l'origine.
                let bytes = unsafe { core::slice::from_raw_parts((r.samples as *const u8).add(offset * 6), count * 6) };
                for (pair, f) in out.chunks_exact_mut(2).zip(bytes.chunks_exact(6)) {
                    pair[0] = (f[0] as u32 | (f[1] as u32) << 8 | (f[2] as u32) << 16) << SHIFT_24_BITS;
                    pair[1] = (f[3] as u32 | (f[4] as u32) << 8 | (f[5] as u32) << 16) << SHIFT_24_BITS;
                }
            }
        }
        api::fence();
        api::set(api::W_PCM_WRITE, write.wrapping_add(2 * frames as u32));
        api::set(api::W_BLOCKS, api::get(api::W_BLOCKS).wrapping_add(1));
        api::set(api::W_FRAMES, api::get(api::W_FRAMES).wrapping_add(frames as u32));
        api::set(api::W_WORK_CYCLES, api::get(api::W_WORK_CYCLES).wrapping_add(cycles().wrapping_sub(started)));
        true
    }
}

/// Dort jusqu'à l'arrêt par le cœur 0, sans accès à la mémoire hors du cœur : interruptions
/// masquées, `wfi` en boucle (une interruption en attente ne fait que refaire un tour).
fn park() -> ! {
    unsafe { core::arch::asm!("cpsid i") };
    loop {
        unsafe { core::arch::asm!("wfi") };
    }
}

#[no_mangle]
pub unsafe extern "C" fn reset() -> ! {
    // La RAM a été mise à zéro et les données copiées par le cœur 0 : la mémoire partagée part
    // de zéro, il reste à la signer.
    api::set(api::W_VERSION, api::VERSION);
    api::fence();
    api::set(api::W_MAGIC, api::MAGIC);
    api::set(api::W_WAKE_WORDS, BLOCK_WORDS);
    // Aucune interruption n'est prise (pas de table) : elles ne servent qu'à sortir de `wfi`.
    core::arch::asm!("cpsid i");
    core::ptr::write_volatile(NVIC_ISER0 as *mut u32, MAILBOX_IRQ);
    start_cycle_counter();
    mailbox::open();
    mailbox::send(Channel::Control, READY, 0);
    let mut engine = Engine { decoder: None, equalizer: None };
    loop {
        api::set(api::W_NOW_CYCLES, cycles());
        engine.command();
        if !engine.work() {
            sleep_until(|| engine.has_command() || engine.can_work());
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
