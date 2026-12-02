//! Notre programme du cœur 1 (`firmware/core1`), vu du cœur 0, par notre propre échange
//! (`core1_api`, `docs/MOTEURS.md` §11) : le cœur 0 remplit le tampon du fichier et envoie les
//! commandes. Le son, décodé et égalisé, est écrit par le cœur 1 dans l'anneau de sa RAM, que
//! le DMA de la sortie lit directement (`playback::ring`) : le cœur 0 n'y touche pas.
//!
//! Mêmes fonctions que `stock::StockCodec`, pour que `Stream` les traite de la même façon.
use super::core1_api as api;
use super::format::Format;
use super::modules;
use crate::engine::effects::equalizer::Equalizer;
use crate::engine::playback::sink::Sink;
use crate::engine::storage::fat::Volume;
use crate::engine::storage::file::File;
use crate::engine::trace;
use minirust_sdk::mmc::SECTOR;
use core::sync::atomic::{AtomicBool, Ordering};
use minirust_sdk::{clock, core1, mailbox};

const CURSOR: usize = 0;
const CHANNEL_CONTROL: u32 = 0;
const CONTROL_READY: u32 = 1;
/// Délai laissé au cœur 1 pour annoncer qu'il est prêt, puis pour ouvrir le morceau.
const READY_WAIT_MS: u32 = 2000;
const OPEN_WAIT_MS: u32 = 5000;
/// Lecture du fichier : au plus 16 secteurs par passage (d'une seule commande quand ils se
/// suivent), et seulement s'il y a au moins cette place, pour lire par gros morceaux.
const SECTORS_PER_PUMP: usize = 16;
const FILE_TOP_UP: u32 = 8 * 1024;
/// En dessous, le cœur 1 risque d'attendre : le cœur 0 ne doit pas s'occuper d'autre chose.
const FILE_LOW: u32 = api::FILE_BYTES / 4;
const BITS_PER_KBIT: u32 = 1000;
const EQUALIZER_WORDS: usize = 2 + 25;
/// Délai laissé au cœur 1 pour finir sa commande en cours, puis pour se mettre en sommeil.
const PARK_WAIT_MS: u32 = 50;
/// Après sa réponse, le cœur 1 a encore quelques instructions avant de dormir.
const PARK_SETTLE_US: u32 = 20;

/// Vrai entre le démarrage de notre programme et son arrêt.
static RUNNING: AtomicBool = AtomicBool::new(false);

/// Attend que `ready` soit vrai, au plus `PARK_WAIT_MS`.
fn wait_for(ready: impl Fn() -> bool) -> bool {
    let start = clock::now_ms();
    while !ready() {
        if clock::now_ms().wrapping_sub(start) > PARK_WAIT_MS {
            return false;
        }
    }
    true
}

/// Arrête le cœur 1. Notre programme est d'abord mis en sommeil (`PARK`) : arrêté en pleine
/// lecture de la mémoire partagée, il bloquait le bus, et le cœur 0 se figeait ensuite à sa
/// première écriture dans la RAM du cœur 1 (vrai lecteur, changement de morceau).
pub fn halt() {
    // `RUNNING` reste vrai jusqu'à ce que le cœur 1 soit garé : `send` le réveille s'il dort
    // (en fin de morceau, il dort jusqu'à la commande suivante).
    if RUNNING.load(Ordering::Relaxed) {
        let parked = wait_for(|| api::get(api::W_COMMAND_DONE) == api::get(api::W_COMMAND_SEQ))
            && send(api::PARK, &[]).is_some_and(|sequence| wait_for(|| done(sequence)));
        RUNNING.store(false, Ordering::Relaxed);
        if !parked {
            trace::step("COEUR 1 : PAS DE SOMMEIL");
        }
        clock::delay_us(PARK_SETTLE_US);
    }
    core1::hold();
}

pub struct OurCodec {
    format: Format,
    file: File,
    hertz: u32,
    bits: u32,
    duration_ms: u32,
    /// Commandes à envoyer dès que le cœur 1 a fini la précédente.
    seek_to: Option<u32>,
    equalizer: Option<[u32; EQUALIZER_WORDS]>,
    /// Numéro du saut envoyé, tant qu'il n'est pas fait : le son ne se reprend pas.
    seeking: Option<u32>,
    /// `PLAY` envoyé : après l'égaliseur, pour que le premier bloc soit déjà égalisé.
    playing: bool,
}

/// Réveille le cœur 1 s'il dort : il vient d'avoir de quoi faire.
pub fn wake() {
    // Ce qui vient d'être écrit (place, commande, octets) doit être visible du cœur 1 avant de
    // lire son drapeau : sinon chacun peut lire l'ancien état de l'autre, et le réveil se perd.
    api::fence();
    if RUNNING.load(Ordering::Relaxed) && api::get(api::W_SLEEPING) != 0 {
        mailbox::send(api::WAKE_CHANNEL, api::WAKE, 0);
    }
}

/// Le son vient de libérer de la place dans l'anneau (`free` mots) : réveille le cœur 1 s'il
/// en attendait autant.
pub fn wake_for_space(free: u32) {
    if free >= api::get(api::W_WAKE_WORDS) {
        wake();
    }
}

fn file_free() -> u32 {
    api::FILE_BYTES - api::get(api::W_FILE_WRITE).wrapping_sub(api::get(api::W_FILE_READ))
}

/// Envoie une commande si le cœur 1 a fini la précédente ; rend son numéro.
fn send(command: u32, args: &[u32]) -> Option<u32> {
    let sequence = api::get(api::W_COMMAND_SEQ);
    if api::get(api::W_COMMAND_DONE) != sequence {
        return None;
    }
    for (i, &value) in args.iter().enumerate() {
        api::set(api::W_ARGS + i as u32, value);
    }
    api::set(api::W_COMMAND, command);
    api::fence();
    let sequence = sequence.wrapping_add(1);
    api::set(api::W_COMMAND_SEQ, sequence);
    wake();
    Some(sequence)
}

fn done(sequence: u32) -> bool {
    api::get(api::W_COMMAND_DONE) == sequence
}

impl OurCodec {
    /// Charge notre programme, l'attend, puis lui fait ouvrir le morceau.
    pub fn open(format: Format, file: File, volume: &mut Volume) -> Option<OurCodec> {
        trace::step("ARRET DU COEUR 1");
        halt();
        mailbox::reset();
        trace::step("COPIE DU PROGRAMME");
        if !modules::load(modules::CORE1_PROGRAM) {
            trace::step("PROGRAMME ILLISIBLE");
            return None;
        }
        trace::step("DEMARRAGE DU COEUR 1");
        core1::release();
        RUNNING.store(true, Ordering::Relaxed);
        let start = clock::now_ms();
        loop {
            if let Some((CONTROL_READY, _)) = mailbox::receive(CHANNEL_CONTROL) {
                break;
            }
            if clock::now_ms().wrapping_sub(start) > READY_WAIT_MS {
                trace::step("COEUR 1 MUET");
                return None;
            }
        }
        if api::get(api::W_MAGIC) != api::MAGIC || api::get(api::W_VERSION) != api::VERSION {
            trace::report("COEUR 1 : MAUVAISE VERSION", &[api::get(api::W_MAGIC), api::get(api::W_VERSION)]);
            return None;
        }
        let mut codec = OurCodec { format, file, hertz: 0, bits: 0, duration_ms: 0, seek_to: None, equalizer: None, seeking: None, playing: false };
        let sequence = send(api::OPEN, &[format.stock_id(), codec.file.size()])?;
        trace::step("OUVERTURE PAR LE COEUR 1");
        let start = clock::now_ms();
        while !done(sequence) {
            codec.serve_file(volume);
            if clock::now_ms().wrapping_sub(start) > OPEN_WAIT_MS {
                trace::step("COEUR 1 : OUVERTURE SANS REPONSE");
                halt();
                return None;
            }
        }
        api::fence();
        if api::get(api::W_STATUS) != api::OPENED {
            trace::step("COEUR 1 : OUVERTURE ECHOUEE");
            halt();
            return None;
        }
        codec.hertz = api::get(api::W_HERTZ);
        codec.bits = api::get(api::W_BITS);
        codec.duration_ms = api::get(api::W_DURATION_MS);
        trace::step("COEUR 1 : MORCEAU OUVERT");
        Some(codec)
    }

    /// Sert un déplacement demandé par le cœur 1, puis complète le tampon du fichier.
    fn serve_file(&mut self, volume: &mut Volume) {
        let request = api::get(api::W_FILE_SEEK_SEQ);
        if request != api::get(api::W_FILE_SEEK_DONE) {
            api::fence();
            self.file.seek(CURSOR, api::get(api::W_FILE_SEEK_OFFSET));
            // Le cœur 1 attend : son compteur de lecture ne bouge pas, on vide le tampon.
            api::set(api::W_FILE_WRITE, api::get(api::W_FILE_READ));
            api::set(api::W_FILE_END, 0);
            api::fence();
            api::set(api::W_FILE_SEEK_DONE, request);
            wake();
        }
        if api::get(api::W_FILE_END) != 0 || file_free() < FILE_TOP_UP {
            return;
        }
        let mut budget = SECTORS_PER_PUMP * SECTOR;
        while budget > 0 {
            let write = api::get(api::W_FILE_WRITE);
            let start = write % api::FILE_BYTES;
            let wanted = (file_free() as usize).min((api::FILE_BYTES - start) as usize).min(budget);
            if wanted == 0 {
                return;
            }
            let count = self.file.read(CURSOR, volume, (api::FILE_BASE + start) as *mut u8, wanted);
            if count == 0 {
                api::set(api::W_FILE_END, 1);
                wake();
                return;
            }
            api::fence();
            api::set(api::W_FILE_WRITE, write.wrapping_add(count as u32));
            wake();
            budget = budget.saturating_sub(count.max(SECTOR));
        }
    }

    /// Envoie les commandes en attente, une à la fois.
    fn send_pending(&mut self) {
        if let Some(position) = self.seek_to {
            if let Some(sequence) = send(api::SEEK, &[position]) {
                self.seek_to = None;
                self.seeking = Some(sequence);
            }
            return;
        }
        if let Some(words) = self.equalizer {
            if send(api::EQUALIZER, &words).is_some() {
                self.equalizer = None;
            }
            return;
        }
        if !self.playing && send(api::PLAY, &[]).is_some() {
            self.playing = true;
        }
    }

    /// Saut fait : la sortie, au repos depuis `Stream::seek`, repartira du nouveau son.
    fn finish_seek(&mut self) {
        let Some(sequence) = self.seeking else { return };
        if done(sequence) {
            api::fence();
            api::set(api::W_PCM_READ, api::get(api::W_PCM_START));
            self.seeking = None;
            wake();
        }
    }

    /// À appeler en boucle : fichier et commandes. Le son ne passe plus par ici.
    pub fn pump(&mut self, volume: &mut Volume, _sink: &mut Sink) {
        self.serve_file(volume);
        self.send_pending();
        self.finish_seek();
    }

    /// Vrai tant qu'un saut n'est pas fait : l'anneau contient encore l'ancien son, la sortie
    /// ne doit pas repartir.
    pub fn holding(&self) -> bool {
        self.seek_to.is_some() || self.seeking.is_some()
    }

    /// Demande un saut à `position_ms`. Le son déjà prêt est abandonné.
    pub fn seek(&mut self, position_ms: u32) {
        self.seek_to = Some(position_ms);
    }

    fn file_wanted(&self) -> bool {
        api::get(api::W_FILE_SEEK_SEQ) != api::get(api::W_FILE_SEEK_DONE)
            || (api::get(api::W_FILE_END) == 0 && file_free() >= FILE_TOP_UP)
    }

    /// Vrai si `pump` a quelque chose à faire.
    pub fn busy(&self, _sink: &Sink) -> bool {
        self.file_wanted() || self.seek_to.is_some() || self.equalizer.is_some() || !self.playing || self.seeking.is_some_and(done)
    }

    /// Vrai si le cœur 1 risque d'attendre le cœur 0 (tampon du fichier bas, saut à servir) :
    /// une tâche du cœur 0 (la pochette) s'arrête alors.
    pub fn needs_core0(&self, _sink: &Sink) -> bool {
        let file_low = api::get(api::W_FILE_END) == 0 && api::FILE_BYTES - file_free() < FILE_LOW;
        api::get(api::W_FILE_SEEK_SEQ) != api::get(api::W_FILE_SEEK_DONE)
            || file_low
            || self.seek_to.is_some()
            || !self.playing
            || self.seeking.is_some_and(done)
    }

    /// Le cœur 1 a tout décodé ; `Stream` attend ensuite que l'anneau se vide.
    pub fn finished(&self) -> bool {
        !self.holding() && api::get(api::W_STATUS) == api::ENDED
    }

    /// Débit en kbit/s (le dernier annoncé par le décodeur).
    pub fn bitrate(&self) -> u32 {
        api::get(api::W_BITRATE) / BITS_PER_KBIT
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

    /// Confie l'égaliseur (ou son absence) au cœur 1.
    pub fn set_equalizer(&mut self, equalizer: Option<&Equalizer>) {
        let mut words = [0u32; EQUALIZER_WORDS];
        if let Some((gain, sections)) = equalizer.map(|equalizer| equalizer.parts()) {
            words[0] = 1;
            words[1] = gain as u32;
            for (i, value) in sections.iter().flatten().enumerate() {
                words[2 + i] = *value as u32;
            }
        }
        self.equalizer = Some(words);
    }

    /// Arrête le cœur 1.
    pub fn stop(&self) {
        halt();
    }
}
