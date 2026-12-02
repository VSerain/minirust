//! Dialogue avec un décodeur d'origine, sur le cœur 1.
//!
//! Le décodeur ne touche pas au stockage : il réclame ses octets au cœur 0 par la
//! mailbox. Déroulement, relevé sur le firmware d'origine :
//!
//! 1. cœur 1 prêt (canal 0) ;
//! 2. le cœur 0 envoie une fiche du fichier (`FILE_INFO`), puis `OPEN` ;
//! 3. le décodeur lit ce qu'il veut (`READ`, `SEEK`) et répond `OPENED` ou `FAILED` ;
//! 4. à chaque `DECODE`, il répond `DECODED` avec une fiche qui pointe vers le son.
//!
//! Le son est rendu en entiers 16 bits, ou 24 bits sur trois octets, gauche puis
//! droite. Il faut le recopier avant le `DECODE` suivant.
use core::sync::atomic::{AtomicU32, Ordering};
use crate::engine::trace;
use super::format::Format;
use super::modules;
use crate::engine::playback::sink::Sink;
use crate::engine::storage::fat::Volume;
use crate::engine::storage::file::File;
use minirust_sdk::mmc::SECTOR;
use minirust_sdk::{clock, core1, mailbox};

const CHANNEL_CONTROL: u32 = 0;
const CHANNEL_DECODE: u32 = 1;
const CHANNEL_FILE: u32 = 2;

const CONTROL_READY: u32 = 1;
const OPEN: u32 = 1;
const FAILED: u32 = 2;
const OPENED: u32 = 3;
const DECODE: u32 = 4;
const DECODED: u32 = 5;
const END: u32 = 6;
/// Saut dans le morceau : la donnée est la position voulue, en millisecondes.
const SEEK_TO: u32 = 11;
const SEEK_TO_DONE: u32 = 12;
const FILE_INFO: u32 = 101;
const FILE_INFO_DONE: u32 = 102;
const SEEK: u32 = 105;
const SEEK_DONE: u32 = 106;
const READ: u32 = 107;
const READ_DONE: u32 = 108;

/// Fiche du fichier, dans la RAM du cœur 0. Seuls ces champs sont compris.
const BITS_PER_KBIT: u32 = 1000;
const INFO_WORDS: usize = 64;
const INFO_SIZE: usize = 1;
const INFO_CODEC: usize = 5;
const INFO_CODEC_AGAIN: usize = 9;
const INFO_CONTAINER: usize = 10;
const CONTAINER_FLAGS_MP4: u32 = 0x0002_0100;
const CONTAINER_AAC: u32 = 7;

/// Fiche renvoyée par le décodeur, en octets depuis son début.
const RESULT_POSITION_MS: u32 = 0x00;
const RESULT_DURATION_MS: u32 = 0x04;
const RESULT_BITRATE: u32 = 0x08;
const RESULT_BITS: u32 = 0x0C;
const RESULT_HERTZ: u32 = 0x10;
const RESULT_SAMPLES: u32 = 0x1C;
const RESULT_FRAMES: u32 = 0x20;

/// Demande de lecture : tampon, taille et curseur. En fin de lecture, le cœur 0
/// remplace la taille par la nouvelle position : le décodeur la garde pour ses calculs.
const REQUEST_BUFFER: u32 = 0;
const REQUEST_LENGTH: u32 = 4;
const REQUEST_CURSOR: u32 = 8;
/// Demande de déplacement : décalage, origine et curseur.
const SEEK_OFFSET: u32 = 0;
const SEEK_ORIGIN: u32 = 4;
const SEEK_CURSOR: u32 = 8;
const ORIGIN_START: u32 = 0;
const ORIGIN_CURRENT: u32 = 1;

/// Secteurs lus à chaque passage, pour garder la main sur les touches et l'audio. Lus d'une
/// seule commande quand ils se suivent (`Host::read_blocks`).
const SECTORS_PER_PUMP: usize = 16;
/// Silence à attendre sur le canal fichier avant `DECODE`, en millisecondes. Le canal n'a
/// qu'un emplacement, et le décodeur n'attend pas qu'il soit libre : `DECODE` envoyé pendant
/// une lecture anticipée lui ferait enchaîner des demandes qui s'écrasent. Compté en temps
/// et non en passages de boucle : le cœur 0 dort pendant l'attente (chaque message du
/// décodeur le réveille), au lieu de tourner à vide environ 1 ms par bloc.
const DECODE_QUIET_MS: u32 = 2;

/// Version `etapes` : où passe le temps d'un décodage. Durées en ms cumulées, depuis le
/// dernier relevé : du `DECODE` envoyé à la réponse du cœur 1, et de la demande de fichier
/// du cœur 1 à notre réponse.
static DECODES: AtomicU32 = AtomicU32::new(0);
static DECODE_MS: AtomicU32 = AtomicU32::new(0);
static READS: AtomicU32 = AtomicU32::new(0);
static READ_MS: AtomicU32 = AtomicU32::new(0);

/// Décodages, leur durée moyenne en ms, demandes de fichier, leur durée moyenne en ms ;
/// remis à zéro à chaque appel.
pub fn take_timings() -> [u32; 4] {
    let decodes = DECODES.swap(0, Ordering::Relaxed);
    let decode_ms = DECODE_MS.swap(0, Ordering::Relaxed);
    let reads = READS.swap(0, Ordering::Relaxed);
    let read_ms = READ_MS.swap(0, Ordering::Relaxed);
    [decodes, decode_ms / decodes.max(1), reads, read_ms / reads.max(1)]
}
const FRAMES_PER_PUMP: usize = 128;
/// Place à garder libre dans l'anneau pour lancer un décodage sans attendre un tic : un
/// huitième, 2048 trames, plus que n'en rend un décodage MP3 (1152).
const ROOM_FOR_DECODE: usize = 8;
const START_TRIES: u32 = 40_000_000;
/// Délai laissé au cœur 1 pour annoncer qu'il est prêt : il le fait en quelques ms.
const READY_WAIT_MS: u32 = 2000;
/// Octets surveillés sous la pile initiale du cœur 1, et le motif qu'on y écrit.
const STACK_PROBE_BYTES: u32 = 64;
const STACK_PATTERN: u32 = 0x5A5A_A5A5;
/// Passages sans demande à attendre avant `OPEN`. Entre `FILE_INFO_DONE` et `OPEN`, le
/// décodeur lit encore : le firmware d'origine ne lui rend rien, sans changer de position.
const QUIET_PUMPS: u32 = 2000;

static mut INFO: [u32; INFO_WORDS] = [0; INFO_WORDS];

/// Fin de la période de silence avant `DECODE`, comptée d'ici.
fn quiet_until() -> u32 {
    clock::now_ms().wrapping_add(DECODE_QUIET_MS)
}

struct Transfer {
    request: u32,
    target: u32,
    left: u32,
    done: u32,
    cursor: usize,
}

pub struct StockCodec {
    format: Format,
    file: File,
    transfer: Option<Transfer>,
    /// Compte à rebours avant `OPEN`, une fois la fiche reçue par le décodeur.
    quiet: Option<u32>,
    /// Vrai entre la fiche et `OPEN` : les lectures ne rendent rien.
    closed: bool,
    /// Moment (`clock::now_ms`) à partir duquel envoyer `DECODE`, quand le décodeur attend
    /// du travail ; repoussé tant qu'il lit le fichier.
    decode_at: Option<u32>,
    /// Pour `take_timings` : quand le décodage et la demande de fichier en cours ont commencé.
    decode_started: u32,
    read_started: u32,
    /// Vrai entre `DECODE` et sa réponse : le décodeur ne doit pas être dérangé.
    decoding: bool,
    /// Saut demandé, envoyé dès que le décodeur est libre.
    seek_to: Option<u32>,
    /// Vrai entre `SEEK_TO` et sa réponse.
    seeking: bool,
    /// Son reçu, en cours de recopie.
    waiting: Option<u32>,
    /// Trames déjà recopiées.
    taken: usize,
    finished: bool,
    hertz: u32,
    bits: u32,
    /// Débit annoncé par le décodeur, en bit/s.
    bitrate: u32,
    duration_ms: u32,
}

/// Lit un mot dans une fiche que le cœur 1 a écrite dans sa RAM.
fn word(address: u32) -> u32 {
    unsafe { core::ptr::read_volatile(address as *const u32) }
}

fn set_word(address: u32, value: u32) {
    unsafe { core::ptr::write_volatile(address as *mut u32, value) };
}

fn fill_info(format: Format, size: u32) -> u32 {
    let info = unsafe { &mut *core::ptr::addr_of_mut!(INFO) };
    info.fill(0);
    info[INFO_SIZE] = size;
    info[INFO_CODEC] = format.stock_id();
    info[INFO_CODEC_AGAIN] = format.stock_id();
    match format {
        Format::Aac => {
            info[0] = CONTAINER_FLAGS_MP4;
            info[INFO_CONTAINER] = CONTAINER_AAC;
        }
        _ => {}
    }
    info.as_ptr() as u32
}

impl StockCodec {
    /// Lance le décodeur et attend qu'il ait lu l'en-tête du fichier.
    pub fn open(format: Format, file: File, volume: &mut Volume) -> Option<StockCodec> {
        trace::step("ARRET DU COEUR 1");
        // Notre programme a pu tourner avant : il est mis en sommeil d'abord.
        super::ours::halt();
        mailbox::reset();
        trace::step("COPIE DU DECODEUR");
        if !modules::load(format.stock_id()) {
            trace::step("DECODEUR ILLISIBLE");
            return None;
        }
        let mut codec = StockCodec {
            format,
            file,
            transfer: None,
            quiet: None,
            closed: false,
            decode_at: Some(quiet_until()),
            decoding: false,
            decode_started: 0,
            read_started: 0,
            seek_to: None,
            seeking: false,
            waiting: None,
            taken: 0,
            finished: false,
            hertz: 0,
            bits: 0,
            bitrate: 0,
            duration_ms: 0,
        };
        // Version `etapes` : un motif sous la pile initiale du cœur 1 dira s'il a tourné.
        let stack = unsafe { core::ptr::read_volatile(core1::CODE as *const u32) };
        let probe = (stack.wrapping_sub(STACK_PROBE_BYTES)..stack).step_by(4);
        if trace::enabled() && (core1::CODE..core1::CODE + core1::RAM_BYTES as u32).contains(&stack.wrapping_sub(4)) {
            for at in probe.clone() {
                unsafe { core::ptr::write_volatile(at as *mut u32, STACK_PATTERN) };
            }
        }
        trace::step("DEMARRAGE DU COEUR 1");
        core1::release();
        trace::step("ATTENTE DU COEUR 1");
        if codec.wait_ready().is_none() {
            let touched = if (core1::CODE..core1::CODE + core1::RAM_BYTES as u32).contains(&stack.wrapping_sub(4)) {
                probe.filter(|at| unsafe { core::ptr::read_volatile(*at as *const u32) } != STACK_PATTERN).count() as u32
            } else {
                u32::MAX
            };
            trace::report("COEUR 1 MUET", &[modules::copy_errors(), touched, mailbox::status_to_core0(), mailbox::status_to_core1()]);
            return None;
        }
        mailbox::send(CHANNEL_FILE, FILE_INFO, fill_info(format, codec.file.size()));
        trace::step("OUVERTURE PAR LE DECODEUR");
        if codec.wait_opened(volume).is_none() {
            trace::step("DECODEUR : OUVERTURE ECHOUEE");
            return None;
        }
        trace::step("DECODEUR OUVERT");
        Some(codec)
    }

    fn wait_ready(&self) -> Option<()> {
        let start = clock::now_ms();
        while clock::now_ms().wrapping_sub(start) < READY_WAIT_MS {
            if let Some((CONTROL_READY, _)) = mailbox::receive(CHANNEL_CONTROL) {
                return Some(());
            }
        }
        None
    }

    fn wait_opened(&mut self, volume: &mut Volume) -> Option<()> {
        for _ in 0..START_TRIES {
            self.serve_file(volume);
            self.count_down_to_open();
            match mailbox::receive(CHANNEL_DECODE) {
                Some((OPENED, result)) => {
                    self.hertz = word(result + RESULT_HERTZ);
                    self.bits = word(result + RESULT_BITS);
                    self.bitrate = word(result + RESULT_BITRATE);
                    self.duration_ms = word(result + RESULT_DURATION_MS);
                    return Some(());
                }
                Some((FAILED, _)) => return None,
                _ => {}
            }
        }
        None
    }

    fn count_down_to_open(&mut self) {
        match self.quiet {
            Some(0) => {
                self.quiet = None;
                self.closed = false;
                mailbox::send(CHANNEL_DECODE, OPEN, 0);
            }
            Some(left) => self.quiet = Some(left - 1),
            None => {}
        }
    }

    /// Répond aux demandes de fichier du décodeur.
    fn serve_file(&mut self, volume: &mut Volume) {
        if self.transfer.is_none() {
            match mailbox::receive(CHANNEL_FILE) {
                Some((READ, _)) if self.closed => {
                    self.quiet = Some(QUIET_PUMPS);
                    mailbox::send(CHANNEL_FILE, READ_DONE, 0);
                }
                Some((READ, request)) => {
                    self.quiet = self.quiet.map(|_| QUIET_PUMPS);
                    self.read_started = clock::now_ms();
                    self.transfer = Some(Transfer {
                        request,
                        target: word(request + REQUEST_BUFFER),
                        left: word(request + REQUEST_LENGTH),
                        done: 0,
                        cursor: word(request + REQUEST_CURSOR) as usize,
                    });
                }
                Some((SEEK, request)) => {
                    let cursor = word(request + SEEK_CURSOR) as usize;
                    let offset = word(request + SEEK_OFFSET);
                    let base = match word(request + SEEK_ORIGIN) {
                        ORIGIN_START => 0,
                        ORIGIN_CURRENT => self.file.position(cursor),
                        _ => self.file.size(),
                    };
                    self.file.seek(cursor, base.wrapping_add(offset));
                    mailbox::send(CHANNEL_FILE, SEEK_DONE, 0);
                }
                Some((FILE_INFO_DONE, _)) => {
                    self.quiet = Some(QUIET_PUMPS);
                    self.closed = matches!(self.format, Format::Ogg);
                }
                _ => {}
            }
        }
        let Some(transfer) = &mut self.transfer else { return };
        let mut budget = SECTORS_PER_PUMP * SECTOR;
        while budget > 0 {
            let wanted = (transfer.left as usize).min(budget);
            let target = (transfer.target + transfer.done) as *mut u8;
            let count = if wanted == 0 { 0 } else { self.file.read(transfer.cursor, volume, target, wanted) };
            transfer.done += count as u32;
            transfer.left -= count as u32;
            budget = budget.saturating_sub(count.max(SECTOR));
            if count == 0 || transfer.left == 0 {
                set_word(transfer.request + REQUEST_LENGTH, self.file.position(transfer.cursor));
                mailbox::send(CHANNEL_FILE, READ_DONE, transfer.done);
                READS.fetch_add(1, Ordering::Relaxed);
                READ_MS.fetch_add(clock::now_ms().wrapping_sub(self.read_started), Ordering::Relaxed);
                self.transfer = None;
                // Le décodeur doit avoir traité cette réponse avant de recevoir `OPEN`.
                self.quiet = self.quiet.map(|_| QUIET_PUMPS);
                return;
            }
        }
    }

    /// Recopie le son vers la sortie, par tranches pour ne jamais la retarder, puis
    /// relance le décodage.
    fn take_block(&mut self, sink: &mut Sink) {
        let Some(result) = self.waiting else { return };
        let frames = word(result + RESULT_FRAMES) as usize;
        let count = (frames - self.taken).min(FRAMES_PER_PUMP).min(sink.free_frames());
        let samples = word(result + RESULT_SAMPLES) as *const u8;
        if self.bits == 16 && samples as usize % 4 == 0 {
            // Un mot par trame, lu d'un coup dans la RAM du cœur 1, au lieu de quatre octets.
            let frames = unsafe { core::slice::from_raw_parts((samples as *const u32).add(self.taken), count) };
            sink.push_16_frames(frames);
        } else if self.bits == 16 {
            let bytes = unsafe { core::slice::from_raw_parts(samples.add(self.taken * 4), count * 4) };
            for f in bytes.chunks_exact(4) {
                sink.push_16(i16::from_le_bytes([f[0], f[1]]), i16::from_le_bytes([f[2], f[3]]));
            }
        } else {
            let bytes = unsafe { core::slice::from_raw_parts(samples.add(self.taken * 6), count * 6) };
            for f in bytes.chunks_exact(6) {
                sink.push_24(f[0] as u32 | (f[1] as u32) << 8 | (f[2] as u32) << 16, f[3] as u32 | (f[4] as u32) << 8 | (f[5] as u32) << 16);
            }
        }
        self.taken += count;
        if self.taken < frames {
            return;
        }
        self.taken = 0;
        self.waiting = None;
        // Le décodeur MP4 ne signale pas la fin : seule la durée la marque.
        let mp4 = self.format == Format::Aac;
        if mp4 && word(result + RESULT_POSITION_MS) >= self.duration_ms {
            self.finished = true;
        } else {
            self.decode_at = Some(quiet_until());
        }
    }

    fn count_down_to_decode(&mut self, sink: &Sink) {
        let Some(at) = self.decode_at else { return };
        if self.transfer.is_some() {
            self.decode_at = Some(quiet_until());
            return;
        }
        // Peu d'avance : on relance sans attendre. Sur le vrai lecteur, attendre ici laissait
        // le cœur 1 inactif entre deux trames, et le son se hachait.
        let low = sink.free_frames() > sink.capacity_frames() / 2;
        if low || clock::now_ms().wrapping_sub(at) as i32 >= 0 {
            self.decode_at = None;
            self.decoding = true;
            self.decode_started = clock::now_ms();
            mailbox::send(CHANNEL_DECODE, DECODE, 0);
        }
    }

    /// Demande un saut à `position_ms`. Le son déjà reçu est abandonné.
    pub fn seek(&mut self, position_ms: u32) {
        self.seek_to = Some(position_ms);
        self.finished = false;
    }

    /// Envoie le saut demandé dès que le décodeur a fini son travail en cours.
    fn send_seek(&mut self) {
        if self.decoding || self.seeking || self.transfer.is_some() {
            return;
        }
        let Some(position) = self.seek_to.take() else { return };
        self.waiting = None;
        self.taken = 0;
        self.decode_at = None;
        self.seeking = true;
        mailbox::send(CHANNEL_DECODE, SEEK_TO, position);
    }

    /// À appeler en boucle : fait avancer la lecture du fichier et le décodage.
    pub fn pump(&mut self, volume: &mut Volume, sink: &mut Sink) {
        self.serve_file(volume);
        match mailbox::receive(CHANNEL_DECODE) {
            Some((DECODED, result)) => {
                self.decoding = false;
                DECODES.fetch_add(1, Ordering::Relaxed);
                DECODE_MS.fetch_add(clock::now_ms().wrapping_sub(self.decode_started), Ordering::Relaxed);
                self.waiting = Some(result);
                // Certains décodeurs ne connaissent le débit qu'après la première trame.
                if self.bitrate == 0 {
                    self.bitrate = word(result + RESULT_BITRATE);
                }
            }
            Some((END, _)) => {
                self.decoding = false;
                self.finished = true;
            }
            Some((SEEK_TO_DONE, _)) => {
                self.seeking = false;
                self.decode_at = Some(quiet_until());
            }
            _ => {}
        }
        self.send_seek();
        if self.seek_to.is_none() {
            self.take_block(sink);
        }
        self.count_down_to_decode(sink);
    }

    /// Vrai si `pump` a quelque chose à faire sans attendre le décodeur ni la sortie.
    pub fn busy(&self, sink: &Sink) -> bool {
        // L'attente avant `DECODE` (2 ms) occupe tant que l'anneau a de la place : dormir
        // jusqu'au tic suivant (10 ms) à chaque trame laissait, sur le vrai lecteur, l'anneau à
        // moitié vide (~185 ms d'avance), et le défilement d'une liste coupait le son. Anneau
        // presque plein, le cœur 0 peut dormir.
        self.transfer.is_some()
            || self.seek_to.is_some()
            || (self.waiting.is_some() && sink.free_frames() != 0)
            || (self.decode_at.is_some() && sink.free_frames() > sink.capacity_frames() / ROOM_FOR_DECODE)
    }

    /// Vrai si le cœur 1 attend le cœur 0 : une demande ou un résultat dans la mailbox, un
    /// fichier à servir, du son à reprendre, ou un décodage à relancer. Une tâche du cœur 0
    /// (la pochette) s'arrête alors : pendant ce temps, le cœur 1 ne décode rien.
    pub fn needs_core0(&self, sink: &Sink) -> bool {
        let room = sink.free_frames() > sink.capacity_frames() / ROOM_FOR_DECODE;
        let decode_due = match self.decode_at {
            Some(at) => sink.free_frames() > sink.capacity_frames() / 2 || clock::now_ms().wrapping_sub(at) as i32 >= 0,
            None => false,
        };
        mailbox::status_to_core0() != 0
            || self.transfer.is_some()
            || self.seek_to.is_some()
            || (self.waiting.is_some() && sink.free_frames() != 0)
            || (decode_due && room)
    }

    pub fn finished(&self) -> bool {
        self.finished && self.waiting.is_none() && self.seek_to.is_none() && !self.seeking
    }

    /// Débit en kbit/s.
    pub fn bitrate(&self) -> u32 {
        self.bitrate / BITS_PER_KBIT
    }

    pub fn hertz(&self) -> u32 {
        self.hertz
    }

    pub fn bits(&self) -> u32 {
        self.bits
    }

    pub fn duration_ms(&self) -> u32 {
        self.duration_ms
    }

    pub fn format(&self) -> Format {
        self.format
    }

    /// Arrête le décodeur.
    pub fn stop(&self) {
        core1::hold();
    }
}
