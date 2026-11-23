//! Notre programme du cœur 1 (`firmware/core1`), vu du cœur 0, par notre propre échange
//! (`core1_api`, `docs/MOTEURS.md` §11) : le cœur 0 remplit le tampon du fichier, envoie les
//! commandes, et reprend le son décodé et égalisé dans l'anneau de la sortie.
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
use echo_sdk::mmc::SECTOR;
use echo_sdk::{clock, core1, mailbox};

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
/// Mots de son repris au plus par passage, pour ne pas retarder le reste.
const WORDS_PER_PUMP: usize = 4096;
const BITS_PER_KBIT: u32 = 1000;
const EQUALIZER_WORDS: usize = 2 + 25;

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

fn file_free() -> u32 {
    api::FILE_BYTES - api::get(api::W_FILE_WRITE).wrapping_sub(api::get(api::W_FILE_READ))
}

fn pcm_available() -> u32 {
    api::get(api::W_PCM_WRITE).wrapping_sub(api::get(api::W_PCM_READ))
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
    Some(sequence)
}

fn done(sequence: u32) -> bool {
    api::get(api::W_COMMAND_DONE) == sequence
}

impl OurCodec {
    /// Charge notre programme, l'attend, puis lui fait ouvrir le morceau.
    pub fn open(format: Format, file: File, volume: &mut Volume) -> Option<OurCodec> {
        trace::step("ARRET DU COEUR 1");
        core1::hold();
        mailbox::reset();
        trace::step("COPIE DU PROGRAMME");
        if !modules::load(modules::CORE1_PROGRAM) {
            trace::step("PROGRAMME ILLISIBLE");
            return None;
        }
        trace::step("DEMARRAGE DU COEUR 1");
        core1::release();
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
                core1::hold();
                return None;
            }
        }
        api::fence();
        if api::get(api::W_STATUS) != api::OPENED {
            trace::step("COEUR 1 : OUVERTURE ECHOUEE");
            core1::hold();
            return None;
        }
        codec.hertz = api::get(api::W_HERTZ);
        codec.bits = api::get(api::W_BITS);
        codec.duration_ms = api::get(api::W_DURATION_MS);
        api::set(api::W_PCM_READ, api::get(api::W_PCM_START));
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
                return;
            }
            api::fence();
            api::set(api::W_FILE_WRITE, write.wrapping_add(count as u32));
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

    /// Reprend le son prêt dans l'anneau de la sortie.
    fn take_sound(&mut self, sink: &mut Sink) {
        if let Some(sequence) = self.seeking {
            if !done(sequence) {
                return;
            }
            // Le son d'avant le saut est abandonné.
            api::fence();
            api::set(api::W_PCM_READ, api::get(api::W_PCM_START));
            self.seeking = None;
        }
        let mut left = WORDS_PER_PUMP;
        while left > 0 {
            let read = api::get(api::W_PCM_READ);
            let start = read % api::PCM_WORDS;
            let spare = sink.ring.spare();
            let count = (pcm_available() as usize).min((api::PCM_WORDS - start) as usize).min(spare.len()).min(left) & !1;
            if count == 0 {
                return;
            }
            api::fence();
            let source = unsafe { core::slice::from_raw_parts((api::PCM_BASE + 4 * start) as *const u32, count) };
            spare[..count].copy_from_slice(source);
            sink.ring.commit(count);
            api::fence();
            api::set(api::W_PCM_READ, read.wrapping_add(count as u32));
            left -= count;
        }
    }

    /// À appeler en boucle : fichier, commandes, son.
    pub fn pump(&mut self, volume: &mut Volume, sink: &mut Sink) {
        self.serve_file(volume);
        self.send_pending();
        self.take_sound(sink);
    }

    /// Demande un saut à `position_ms`. Le son déjà prêt est abandonné.
    pub fn seek(&mut self, position_ms: u32) {
        self.seek_to = Some(position_ms);
    }

    fn file_wanted(&self) -> bool {
        api::get(api::W_FILE_SEEK_SEQ) != api::get(api::W_FILE_SEEK_DONE)
            || (api::get(api::W_FILE_END) == 0 && file_free() >= FILE_TOP_UP)
    }

    fn sound_ready(&self, sink: &Sink) -> bool {
        self.seeking.map_or(true, done) && pcm_available() >= 2 && sink.free_frames() != 0
    }

    /// Vrai si `pump` a quelque chose à faire.
    pub fn busy(&self, sink: &Sink) -> bool {
        self.file_wanted() || self.seek_to.is_some() || self.equalizer.is_some() || !self.playing || self.sound_ready(sink)
    }

    /// Vrai si le cœur 1 risque d'attendre le cœur 0 (tampon du fichier bas, saut à servir),
    /// ou si la sortie manque de son : une tâche du cœur 0 (la pochette) s'arrête alors.
    pub fn needs_core0(&self, sink: &Sink) -> bool {
        let file_low = api::get(api::W_FILE_END) == 0 && api::FILE_BYTES - file_free() < FILE_LOW;
        api::get(api::W_FILE_SEEK_SEQ) != api::get(api::W_FILE_SEEK_DONE)
            || file_low
            || self.seek_to.is_some()
            || !self.playing
            || (self.sound_ready(sink) && sink.free_frames() > sink.capacity_frames() / 2)
    }

    pub fn finished(&self) -> bool {
        self.seek_to.is_none() && self.seeking.is_none() && api::get(api::W_STATUS) == api::ENDED && pcm_available() == 0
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
        core1::hold();
    }
}
