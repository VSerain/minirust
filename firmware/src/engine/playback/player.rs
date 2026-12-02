//! Le lecteur : une file de morceaux, et celui qui joue.
//!
//! Il vit au-dessus des écrans : comme sur le firmware d'origine, la musique continue
//! pendant qu'on parcourt les menus. Chaque écran le fait avancer sans le savoir, en
//! attendant une touche (`ui::context`).
/// Cœur à 232 MHz pendant la lecture, 96 sinon, comme l'origine. Sur le vrai lecteur, à
/// 96 MHz le cœur 1 met 22 ms à décoder une trame MP3 de 26 ms : sans marge, le son se
/// hachait. Seulement sur le 512 Mo, dont l'horloge de stockage à 232 MHz est connue.
fn set_speed(fast: bool) {
    if !minirust_sdk::mmc::internal_is_sd_nand() {
        return;
    }
    let fast = fast && !SLOW_PLAYBACK.load(core::sync::atomic::Ordering::Relaxed);
    clock::set_core_clock(if fast { &minirust_sdk::board::CLOCK_232_MHZ } else { &minirust_sdk::board::CLOCK_96_MHZ });
}

/// Version `etapes`, commande `vitesse` : lecture à 96 MHz, pour mesurer si la marge suffit
/// depuis que la lecture des boutons ne bloque plus le cœur 0.
static SLOW_PLAYBACK: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Choisit la vitesse du cœur pendant la lecture, et l'applique tout de suite.
#[cfg(feature = "etapes")]
pub fn force_slow_playback(slow: bool, playing: bool) {
    SLOW_PLAYBACK.store(slow, core::sync::atomic::Ordering::Relaxed);
    set_speed(playing);
}

/// Temps d'affilée que `tick` peut donner au son, en ms.
const PUMP_BUDGET_MS: u32 = 8;
/// Temps d'un tour quand une pochette est en cours : le son passe d'abord, elle prend le reste.
const COVER_TICK_MS: u32 = 12;
use crate::engine::events::{self, Notice};
use super::feeder;
use minirust_sdk::clock;
use super::output;
use super::playlist;
use super::stream::Stream;
use crate::engine::codecs::format::Format;
use crate::engine::cover::{self, jpeg};
use crate::engine::library::database::TrackRef;
use crate::engine::lyrics::Lyrics;
use crate::engine::storage::drives::{Drive, Drives};
use crate::engine::storage::fat::{Entry, Volume};
use crate::engine::storage::folder::Folder;
use crate::engine::storage::location::Location;
use crate::engine::storage::settings::{Choice, LastTrack, Origin, Settings, EQ_BANDS};
use crate::engine::tags::Tags;
use crate::resources::texts::Label;

/// Au-delà, les morceaux suivants ne sont pas dans la file.
const MAX_QUEUE: usize = 4096;
/// Après ce temps de lecture, « précédent » revient au début du morceau ; avant, il passe au
/// morceau d'avant. 3 s comme l'origine (overlay 33, `0x0308A936`).
const RESTART_AFTER_MS: u32 = 3000;
const MILLISECONDS: u32 = 1000;
/// Au-delà, l'égaliseur ne s'applique pas, sur le firmware d'origine non plus.
const EQUALIZER_MAX_BITS: u32 = 16;
/// Valeur des options paroles et pochette quand elles sont actives.
const OPTION_ON: usize = 0;

/// La file, rangée serrée : deux mots par morceau au lieu de trois. Le support tient dans le
/// bit de poids fort de la position, qui ne dépasse jamais 2 Gio dans un dossier.
static mut QUEUE: [[u32; 2]; MAX_QUEUE] = [[0; 2]; MAX_QUEUE];
const CARD_BIT: u32 = 1 << 31;

fn queue() -> &'static mut [[u32; 2]; MAX_QUEUE] {
    unsafe { &mut *core::ptr::addr_of_mut!(QUEUE) }
}

/// Morceau `index` de la file.
fn queued(index: usize) -> TrackRef {
    let [folder, packed] = queue()[index];
    let drive = if packed & CARD_BIT != 0 { Drive::Card } else { Drive::Internal };
    TrackRef { drive, folder, offset: packed & !CARD_BIT }
}

fn set_queued(index: usize, track: TrackRef) {
    let card = if track.drive == Drive::Card { CARD_BIT } else { 0 };
    queue()[index] = [track.folder, track.offset | card];
}

/// Ce qu'on peut demander au lecteur (`Player::send`).
#[derive(Clone, Copy)]
pub enum Command {
    TogglePause,
    Next,
    /// Début du morceau, ou le précédent si on vient de le commencer.
    Previous,
    /// Coupe (vrai) ou rétablit le son pendant un appui sur avance rapide.
    Hold(bool),
    Seek(u32),
}

/// Commandes en attente au plus : un écran en envoie une ou deux par geste.
const MAX_COMMANDS: usize = 4;

/// Recherche d'un morceau lisible : sens, essais restants, fichier déjà passé.
#[derive(Clone, Copy)]
struct Search {
    backward: bool,
    left: usize,
    skipped: bool,
}

pub struct Player {
    stream: Option<Stream>,
    commands: [Option<Command>; MAX_COMMANDS],
    commands_len: usize,
    paused: bool,
    /// Vrai pendant un appui long sur avance ou retour rapide : le son est coupé.
    held: bool,
    /// Le dernier lancement a passé un fichier illisible.
    unreadable: bool,
    /// Recherche en cours d'un morceau lisible, un essai par passage (`tick`).
    search: Option<Search>,
    count: usize,
    index: usize,
    /// D'où vient la file.
    origin: Origin,
    /// Dossier d'où vient la file, si elle a été lancée depuis l'explorateur.
    location: Option<Location>,
    entry: Entry,
    tags: Tags,
    /// Paroles du morceau, s'il en a et si l'option est active.
    lyrics: Option<Lyrics>,
    /// Pochette en cours de décodage, puis sa taille une fois finie.
    cover: Option<&'static mut jpeg::Decoder>,
    cover_size: Option<(usize, usize)>,
    /// Pochette affichée : dossier du morceau et taille de l'image. Le morceau suivant d'un
    /// même album porte souvent la même : elle n'est alors pas décodée à nouveau.
    cover_key: (u32, u32),
    /// Change à chaque nouveau morceau : l'écran sait ainsi quand tout redessiner.
    serial: u32,
    /// File lancée par une ligne « Aléatoire » : jouée dans le désordre, quel que soit le
    /// mode de lecture choisi dans les réglages.
    shuffled: bool,
}

impl Player {
    pub fn new() -> Player {
        feeder::start();
        Player {
            stream: None,
            commands: [None; MAX_COMMANDS],
            commands_len: 0,
            paused: false,
            held: false,
            unreadable: false,
            search: None,
            count: 0,
            index: 0,
            origin: Origin::Folder,
            location: None,
            entry: Entry::EMPTY,
            tags: Tags::EMPTY,
            lyrics: None,
            cover: None,
            cover_size: None,
            cover_key: (0, 0),
            serial: 0,
            shuffled: false,
        }
    }

    pub fn stream(&self) -> Option<&Stream> {
        self.stream.as_ref()
    }

    /// Vrai si un morceau est ouvert, même en pause, ou en passe de l'être.
    pub fn is_active(&self) -> bool {
        self.stream.is_some() || self.search.is_some()
    }

    /// Vrai s'il y a du travail à faire tout de suite : ne pas dormir.
    pub fn is_busy(&self) -> bool {
        self.cover.is_some() || self.search.is_some() || self.stream.as_ref().map_or(false, |stream| stream.busy())
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn tags(&self) -> &Tags {
        &self.tags
    }

    pub fn serial(&self) -> u32 {
        self.serial
    }

    /// Rang du morceau en cours, à partir de 1, et taille de la file.
    pub fn counter(&self) -> (u32, u32) {
        (self.index as u32 + 1, self.count as u32)
    }

    /// Dossier d'où vient la file.
    pub fn location(&self) -> Option<Location> {
        self.location
    }

    /// Le morceau en cours.
    pub fn current(&self) -> TrackRef {
        queued(self.index)
    }

    /// Lance le fichier `cursor` d'un dossier : tous ses fichiers audio forment la file.
    pub fn play_folder(&mut self, drives: &mut Drives, settings: &mut Settings, folder: &Folder, location: Location, cursor: usize) {
        let (drive, cluster) = (location.drive, folder.cluster());
        let tracks = folder.audio_offsets().map(|offset| TrackRef { drive, folder: cluster, offset });
        self.location = Some(location);
        self.fill(tracks);
        self.begin(drives, settings, Origin::Folder, folder.audio_rank(cursor));
    }

    /// Vide la file, pour la remplir avec `enqueue`.
    pub fn clear_queue(&mut self) {
        self.count = 0;
    }

    /// Ajoute un morceau à la file.
    pub fn enqueue(&mut self, track: TrackRef) {
        if self.count < MAX_QUEUE {
            set_queued(self.count, track);
            self.count += 1;
        }
    }

    /// Lance le morceau `index` de la file remplie avec `enqueue`.
    pub fn play_queue(&mut self, drives: &mut Drives, settings: &mut Settings, origin: Origin, index: usize) {
        self.location = None;
        self.begin(drives, settings, origin, index);
    }

    fn begin(&mut self, drives: &mut Drives, settings: &mut Settings, origin: Origin, index: usize) {
        self.origin = origin;
        self.shuffled = false;
        self.index = index.min(self.count.saturating_sub(1));
        if self.count != 0 {
            self.start(drives, settings, false);
        }
    }

    fn fill(&mut self, tracks: impl Iterator<Item = TrackRef>) {
        self.count = 0;
        tracks.for_each(|track| self.enqueue(track));
    }

    /// Note le dossier d'où vient la file.
    pub fn set_location(&mut self, location: Location) {
        self.location = Some(location);
    }

    /// D'où vient la file.
    pub fn origin(&self) -> Origin {
        self.origin
    }

    /// Joue toute la liste dans le désordre, depuis un morceau tiré au sort (ligne
    /// « Aléatoire »). La file garde son ordre : la reprise et le retour à la liste
    /// retrouvent le morceau à sa place.
    pub fn play_shuffled(&mut self, drives: &mut Drives, settings: &mut Settings, tracks: impl Iterator<Item = TrackRef>, origin: Origin) {
        self.fill(tracks);
        let first = if self.count == 0 { 0 } else { playlist::random() as usize % self.count };
        self.play_queue(drives, settings, origin, first);
        self.shuffled = true;
    }

    /// Mode de lecture de la file en cours.
    pub fn mode(&self, settings: &Settings) -> playlist::Mode {
        if self.shuffled { playlist::Mode::Shuffle } else { playlist::mode(settings) }
    }

    /// Lance le morceau `index` d'une liste quelconque, comme celles de la médiathèque.
    pub fn play(&mut self, drives: &mut Drives, settings: &mut Settings, tracks: impl Iterator<Item = TrackRef>, origin: Origin, index: usize) {
        self.fill(tracks);
        self.play_queue(drives, settings, origin, index);
    }

    fn open(&mut self, volume: &mut Volume, settings: &Settings) -> bool {
        let track = queued(self.index);
        let Some(entry) = volume.entry_at(track.folder, track.offset) else { return false };
        let Some(format) = Format::of(&entry) else { return false };
        self.tags = Tags::read(&entry, volume, format);
        self.load_extras(volume, track.folder, &entry, format, settings);
        self.entry = entry;
        self.stream = Stream::open(volume, &entry, settings);
        self.stream.is_some()
    }

    /// Vrai une fois si le dernier lancement a buté sur un fichier illisible : l'interface
    /// affiche alors « Format non pris en charge ».
    pub fn take_unreadable(&mut self) -> bool {
        core::mem::take(&mut self.unreadable)
    }

    /// Démarre le morceau `index`. Un fichier illisible est passé dans le sens où l'on va,
    /// `backward` en remontant la file, comme sur le firmware d'origine. Si aucun ne
    /// convient, la lecture s'arrête.
    ///
    /// Un seul fichier est essayé par passage : ouvrir un fichier coûte des dizaines de ms
    /// (le programme du cœur 1 est recopié), et une longue suite de fichiers illisibles
    /// figeait l'écran et les touches.
    fn start(&mut self, drives: &mut Drives, settings: &mut Settings, backward: bool) {
        self.close();
        self.paused = false;
        self.unreadable = false;
        set_speed(true);
        self.search = Some(Search { backward, left: self.count, skipped: false });
        self.search_step(drives, settings);
    }

    /// Essaie le morceau `index` ; s'il est illisible, passe au suivant pour le prochain
    /// passage. « Format non pris en charge » n'est annoncé qu'une fois, à la fin.
    fn search_step(&mut self, drives: &mut Drives, settings: &mut Settings) {
        let Some(search) = self.search else { return };
        if search.left == 0 {
            self.search = None;
            self.unreadable = search.skipped;
            set_speed(false);
            return;
        }
        let track = queued(self.index);
        let opened = drives.volume(track.drive).map_or(false, |volume| self.open(volume, settings));
        if !opened {
            self.index = if search.backward { (self.index + self.count - 1) % self.count } else { (self.index + 1) % self.count };
            self.search = Some(Search { left: search.left - 1, skipped: true, ..search });
            return;
        }
        self.search = None;
        self.unreadable = search.skipped;
        self.serial = self.serial.wrapping_add(1);
        events::post(Notice::TrackChanged);
        settings.last_track = Some(LastTrack {
            drive: track.drive,
            folder: track.folder,
            offset: track.offset,
            position_ms: 0,
            origin: self.origin,
            rank: self.index as u16,
        });
        settings.save();
    }

    fn close(&mut self) {
        if let Some(stream) = self.stream.take() {
            stream.stop();
        }
    }

    /// Prépare paroles et pochette, selon les options.
    fn load_extras(&mut self, volume: &mut Volume, folder: u32, entry: &Entry, format: Format, settings: &Settings) {
        self.lyrics = None;
        if settings.get(Choice::Lyrics) == OPTION_ON {
            self.lyrics = Lyrics::open(volume, folder, entry);
        }
        self.cover = None;
        let place = if settings.get(Choice::CoverArt) == OPTION_ON { cover::locate(entry, volume, format) } else { None };
        let key = place.map_or((0, 0), |place| (folder, place.length));
        if key == self.cover_key && self.cover_size.is_some() && key != (0, 0) {
            return;
        }
        self.cover_size = None;
        self.cover_key = key;
        self.cover = place.and_then(|place| jpeg::Decoder::open(entry, place, volume));
    }

    /// Reprend paroles et pochette après un changement d'option.
    pub fn reload_extras(&mut self, drives: &mut Drives, settings: &Settings) {
        let track = queued(self.index);
        let entry = self.entry;
        let Some(format) = Format::of(&entry) else { return };
        if let Some(volume) = drives.volume(track.drive) {
            self.load_extras(volume, track.folder, &entry, format, settings);
        }
    }

    /// Taille de la pochette, une fois décodée.
    pub fn cover_size(&self) -> Option<(usize, usize)> {
        self.cover_size
    }

    /// Tâche de fond : avance le décodage de la pochette d'un pas. Rend vrai s'il en reste.
    ///
    /// Elle prend les creux du son : seulement avec assez de réserve (`comfortable`, au début
    /// d'un morceau elle est vide et le son coupait), et elle rend la main dès que le cœur 1
    /// attend quelque chose (`urgent`) ; la tâche du son repasse alors aussitôt. Par pas fixes
    /// sans regarder le cœur 1, il restait sans travail pendant chaque pas, la réserve baissait,
    /// et la moitié des tours sautaient la pochette : 7,7 s pour 1,2 s de calcul sur le vrai
    /// lecteur.
    pub fn step_cover(&mut self, drives: &mut Drives) -> bool {
        let Some(decoder) = &mut self.cover else { return false };
        let Some(volume) = drives.volume(queued(self.index).drive) else { return false };
        let done = match &self.stream {
            None => decoder.step(volume, COVER_TICK_MS, || false),
            Some(stream) if stream.comfortable() && !stream.urgent() => decoder.step(volume, COVER_TICK_MS, || stream.urgent()),
            Some(_) => {
                decoder.note_skipped();
                return true;
            }
        };
        if done {
            self.cover_size = Some(decoder.size());
            self.cover = None;
            events::post(Notice::CoverReady);
        }
        !done
    }

    /// Demande au lecteur un changement, appliqué à son prochain passage (`tick`). Les écrans
    /// n'ont plus à lui fournir supports et réglages.
    pub fn send(&mut self, command: Command) {
        if self.commands_len < MAX_COMMANDS {
            self.commands[self.commands_len] = Some(command);
            self.commands_len += 1;
        }
    }

    fn apply(&mut self, command: Command, drives: &mut Drives, settings: &mut Settings) {
        match command {
            Command::TogglePause => {
                self.paused = !self.paused;
                events::post(Notice::PauseChanged);
            }
            Command::Next => self.next(drives, settings),
            Command::Previous => self.previous(drives, settings),
            Command::Hold(held) => self.held = held,
            Command::Seek(position_ms) => self.seek(position_ms),
        }
    }

    /// Ligne de paroles du moment, s'il y en a une.
    pub fn lyric_line(&self) -> Option<usize> {
        let second = self.stream.as_ref()?.position_ms() / MILLISECONDS;
        self.lyrics.as_ref()?.line_at(second)
    }

    /// Vrai si le morceau a des paroles à montrer.
    pub fn has_lyrics(&self) -> bool {
        self.lyrics.is_some()
    }

    /// Nombre de lignes de paroles.
    pub fn lyric_count(&self) -> usize {
        self.lyrics.as_ref().map_or(0, |lyrics| lyrics.count())
    }

    /// Texte d'une ligne de paroles.
    pub fn lyric_text(&self, drives: &mut Drives, line: usize) -> Label {
        let track = queued(self.index);
        match (&self.lyrics, drives.volume(track.drive)) {
            (Some(lyrics), Some(volume)) => lyrics.text(volume, line),
            _ => Label::EMPTY,
        }
    }

    /// Note où en est la lecture, avant d'éteindre.
    pub fn remember_position(&self, settings: &mut Settings) {
        if let (Some(stream), Some(track)) = (&self.stream, &mut settings.last_track) {
            track.position_ms = stream.position_ms();
        }
    }

    /// Arrête tout.
    pub fn stop(&mut self) {
        self.close();
        self.search = None;
        self.serial = self.serial.wrapping_add(1);
        events::post(Notice::Stopped);
        set_speed(false);
    }

    /// Fait avancer la lecture. À appeler sans cesse : applique les commandes reçues, sert
    /// le son et enchaîne les morceaux.
    pub fn tick(&mut self, drives: &mut Drives, settings: &mut Settings) {
        for i in 0..self.commands_len {
            if let Some(command) = self.commands[i].take() {
                self.apply(command, drives, settings);
            }
        }
        self.commands_len = 0;
        if self.search.is_some() {
            return self.search_step(drives, settings);
        }
        self.advance(drives, settings);
    }

    fn advance(&mut self, drives: &mut Drives, settings: &mut Settings) {
        let Some(stream) = &mut self.stream else { return };
        let Some(volume) = drives.volume(queued(self.index).drive) else { return self.stop() };
        // Tant qu'il y a du travail, on enchaîne : sur le vrai lecteur, l'interface ne rend la
        // main que toutes les dizaines de ms, et un seul passage par tour hachait le son.
        // Borné pour que les touches restent réactives. La pochette passe à part (`step_cover`).
        let held = self.paused || self.held;
        let start = clock::now_ms();
        let mut playing = stream.pump(volume, held);
        while playing && stream.busy() && clock::now_ms().wrapping_sub(start) < PUMP_BUDGET_MS {
            playing = stream.pump(volume, held);
        }
        if playing {
            return;
        }
        match playlist::after_track(self.index, self.count, self.mode(settings)) {
            Some(index) => {
                self.index = index;
                self.start(drives, settings, false);
            }
            None => self.stop(),
        }
    }

    fn next(&mut self, drives: &mut Drives, settings: &mut Settings) {
        if self.count != 0 {
            self.index = playlist::next(self.index, self.count, self.mode(settings));
            self.start(drives, settings, false);
        }
    }

    /// Revient au début du morceau, ou au précédent si on vient de le commencer.
    fn previous(&mut self, drives: &mut Drives, settings: &mut Settings) {
        let position = self.stream.as_ref().map_or(0, |stream| stream.position_ms());
        if position >= RESTART_AFTER_MS {
            return self.seek(0);
        }
        if self.count != 0 {
            self.index = playlist::previous(self.index, self.count, self.mode(settings));
            self.start(drives, settings, true);
        }
    }

    fn seek(&mut self, position_ms: u32) {
        if let Some(stream) = &mut self.stream {
            stream.seek(position_ms);
        }
    }

    /// Fait entendre le préréglage `preset` sur le morceau en cours, sans l'enregistrer.
    /// `bands` sert à l'égaliseur personnalisé. Le son est coupé le temps du changement,
    /// comme sur le firmware d'origine.
    pub fn preview_equalizer(&mut self, preset: usize, bands: &[i8; EQ_BANDS], settings: &Settings) {
        if let Some(stream) = self.stream.as_mut().filter(|stream| stream.bits() <= EQUALIZER_MAX_BITS) {
            output::mute();
            stream.set_equalizer(preset, bands);
            output::apply_volume(settings);
        }
    }

    /// Applique tout de suite le réglage qui vient d'être validé.
    pub fn apply_choice(&mut self, choice: Choice, settings: &Settings) {
        match choice {
            Choice::Filter => output::apply_filter(settings),
            Choice::Gain => output::apply_gain(settings),
            Choice::Equalizer => self.preview_equalizer(settings.get(choice), &settings.custom_eq, settings),
            _ => {}
        }
    }

    /// Applique le volume et la balance.
    pub fn apply_volume(&self, settings: &Settings) {
        output::apply_volume(settings);
    }
}
