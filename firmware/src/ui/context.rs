//! Ce que tous les écrans partagent : images, réglages, touches et lecteur.
//!
//! Attendre une touche fait aussi avancer la lecture : c'est ce qui laisse la musique
//! jouer pendant qu'on parcourt les menus.
use super::gestures::{Gesture, Gestures};
use crate::engine::exec::{Exec, Next, Task, Tasks, TASKS};
use crate::engine::battery::{self, Battery};
use crate::engine::bluetooth::{Bluetooth, Device, Headset};
use crate::engine::playback::output;
use crate::engine::playback::player::{Command, Player};
use crate::engine::storage::drives::Drives;
use crate::engine::library::database::TrackRef;
use crate::engine::storage::folder::{Folder, Kind};
use crate::engine::storage::location::Location;
use crate::engine::storage::settings::{Choice, Origin, Paired, Settings};
use crate::engine::time::WallClock;
use crate::resources::texts::{self, Label};
use crate::resources::{Image, Pack, Text};
use crate::ui::components::{background, dialog, status_bar};
use crate::ui::theme;
use minirust_sdk::keys::Key;
use minirust_sdk::{backlight, clock, display, power, usb};

/// Temps d'affichage de l'écran d'extinction.
const GOODBYE_MS: u32 = 1500;
/// Cadence de répétition d'une touche enfoncée dans les listes.
/// Assombrissement sous une question (lumière / 2) et sous un message (lumière / 8),
/// mesurés sur le firmware d'origine.
const QUESTION_DIM: u8 = 1;
const MESSAGE_DIM: u8 = 3;
/// Durée du message « Format non pris en charge », mesurée sur le firmware d'origine.
const UNSUPPORTED_MS: u32 = 1000;
/// Délais du menu « Écran », en millisecondes. Le dernier veut dire jamais.
const SCREEN_DELAYS_MS: [u32; 7] = [15_000, 30_000, 60_000, 180_000, 300_000, 1_800_000, u32::MAX];
const MINUTE_MS: u32 = 60_000;
const CONFIRM: Text = Text(57);
/// Valeur de l'option « dossier suivant » quand elle est active.
const FOLDER_SKIP_ON: usize = 1;
const MAX_PENDING_FOLDERS: usize = 256;
const LOW_BATTERY: Text = Text(61);
const LOW_BATTERY_MS: u32 = 2000;
/// Valeur de l'option Bluetooth quand il est coupé.
const BLUETOOTH_OFF: usize = 1;
const CANCEL: Text = Text(58);
/// Délais de l'économiseur. Zéro le désactive, et le dernier veut dire tout de suite.
const SAVER_DELAYS_MS: [u32; 8] = [0, 15_000, 30_000, MINUTE_MS, 3 * MINUTE_MS, 5 * MINUTE_MS, 30 * MINUTE_MS, 1];
/// Économie d'énergie : extinction après ce temps sans geste ni musique. Zéro la désactive.
const POWER_SAVE_MS: [u32; 4] = [0, MINUTE_MS, 5 * MINUTE_MS, 10 * MINUTE_MS];
/// Minuterie d'arrêt, musique ou pas. Zéro la désactive.
const AUTO_OFF_MS: [u32; 6] = [0, 10 * MINUTE_MS, 15 * MINUTE_MS, 30 * MINUTE_MS, 60 * MINUTE_MS, 120 * MINUTE_MS];

pub struct Context {
    pub pack: Pack,
    pub settings: Settings,
    pub drives: Drives,
    pub player: Player,
    pub wall_clock: WallClock,
    pub bluetooth: Bluetooth,
    battery: Battery,
    shown_battery: u8,
    /// Vrai quand le son a été envoyé vers le casque.
    routed_to_headset: bool,
    headset_paused: bool,
    usb_cable: bool,
    library_checked: bool,
    card_seen: bool,
    gestures: Gestures,
    screen_on: bool,
    /// Heure du dernier geste : elle décide quand l'écran s'éteint.
    last_input: u32,
    /// Dernier moment où le lecteur servait : un geste, ou de la musique.
    last_use: u32,
    /// Heure de la minuterie d'arrêt, si elle est armée.
    auto_off_at: Option<u32>,
    go_home: bool,
    /// Ordre, échéances et mesures des tâches de fond (`engine::exec`).
    exec: Exec,
    /// Geste lu par la tâche des touches, pas encore rendu par `gesture`.
    pending_gesture: Option<Gesture>,
    /// L'écran en cours passe par le moteur de rendu : il sait se redessiner, donc se capturer.
    renderable: bool,
    /// Avance rapide à l'aveugle, écran éteint (voir `pocket`).
    pocket_seek: Option<i32>,
    /// Version `etapes` : l'écran ne se met pas en veille (commande `ecran garde`).
    keep_screen: bool,
    /// Version `etapes` : capture d'écran demandée par la console, à faire par l'écran.
    capture_request: bool,
    /// Ne pas dormir entre deux tours (disque USB : le PC attend).
    awake: bool,
    /// Version `etapes` : la console demande l'écran USB (commande `disque`).
    usb_request: bool,
}

/// Ce que fait `tick` : ce qui doit tourner même pendant un long travail (chargement d'un
/// dossier), comme avant le moteur d'exécution.
const TICK_TASKS: Tasks = Tasks::of(&[Task::Console, Task::Sound, Task::Bluetooth, Task::Cover]);
/// Les minuteries et la batterie n'ont pas besoin de passer à chaque tour.
const TIMERS_EVERY_MS: u32 = 100;
const BATTERY_EVERY_MS: u32 = 100;
/// Sans pochette à décoder, la tâche ne regarde qu'à cette cadence s'il en est arrivé une.
const COVER_IDLE_MS: u32 = 20;

impl Context {
    pub fn new(drives: Drives) -> Context {
        let mut gestures = Gestures::new();
        // Le bouton marche est en général encore enfoncé depuis l'allumage : on l'ignore.
        gestures.absorb();
        let settings = Settings::load();
        let mut settings = settings;
        // Sans appareil à retrouver, le module reste éteint.
        if settings.paired.is_none() {
            settings.set(Choice::Bluetooth, BLUETOOTH_OFF);
        }
        let mut pack = Pack::open();
        pack.set_theme(settings.get(Choice::Theme) as u32);
        theme::set(settings.get(Choice::Theme));
        backlight::on(settings.get(Choice::Brightness));
        let now = clock::now_ms();
        let wall_clock = WallClock::start(settings.clock_seconds);
        let mut context = Context {
            pack,
            wall_clock,
            bluetooth: Bluetooth::new(),
            battery: Battery::default(),
            shown_battery: battery::level(),
            routed_to_headset: false,
            headset_paused: false,
            usb_cable: false,
            library_checked: false,
            card_seen: false,
            settings,
            drives,
            player: Player::new(),
            gestures,
            exec: Exec::new(),
            pending_gesture: None,
            renderable: false,
            pocket_seek: None,
            keep_screen: false,
            capture_request: false,
            awake: false,
            usb_request: false,
            screen_on: true,
            last_input: now,
            last_use: now,
            auto_off_at: None,
            go_home: false,
        };
        context.arm_auto_off();
        if let (Some(paired), true) = (context.settings.paired, context.settings.get(Choice::Bluetooth) != BLUETOOTH_OFF) {
            context.bluetooth.power(true);
            context.bluetooth.reconnect(Device { address: paired.address, name: paired.name });
        }
        context
    }

    /// Vrai si l'écran est allumé : sinon, inutile d'animer quoi que ce soit.
    pub fn screen_on(&self) -> bool {
        self.screen_on
    }

    fn set_screen(&mut self, on: bool) {
        self.screen_on = on;
        if on {
            backlight::on(self.settings.get(Choice::Brightness));
        } else {
            backlight::off();
        }
    }

    /// Applique le thème choisi, images et couleurs.
    pub fn apply_theme(&mut self) {
        let index = self.settings.get(Choice::Theme);
        self.pack.set_theme(index as u32);
        theme::set(index);
    }

    /// Après une remise à zéro : les réglages reviennent aux valeurs d'usine.
    pub fn restore_defaults(&mut self) {
        self.player.stop();
        self.settings.restore_defaults();
        self.settings.save();
        self.apply_theme();
        backlight::on(self.settings.get(Choice::Brightness));
    }

    /// Vrai une fois, si les écrans doivent se refermer jusqu'à l'accueil.
    pub fn take_go_home(&mut self) -> bool {
        core::mem::take(&mut self.go_home)
    }

    /// Essaie un niveau de luminosité sans l'enregistrer.
    pub fn preview_brightness(&mut self, level: usize) {
        backlight::on(level);
    }

    /// Démarre la minuterie d'arrêt choisie, ou l'annule.
    pub fn arm_auto_off(&mut self) {
        let delay = AUTO_OFF_MS[self.settings.get(Choice::AutoOff).min(AUTO_OFF_MS.len() - 1)];
        self.auto_off_at = (delay != 0).then(|| clock::now_ms().wrapping_add(delay));
    }

    /// Vrai une fois au démarrage, puis à chaque carte insérée ou retirée.
    pub fn library_check_due(&mut self) -> bool {
        let card = self.drives.card_inserted();
        let due = !self.library_checked || card != self.card_seen;
        self.library_checked = true;
        self.card_seen = card;
        due
    }

    /// Suit la batterie : icône à jour, et extinction propre quand elle est vide.
    fn check_battery(&mut self) {
        let empty = self.battery.poll();
        if battery::level() != self.shown_battery {
            self.shown_battery = battery::level();
            if self.screen_on {
                status_bar::draw_battery(&mut self.pack);
            }
        }
        if empty {
            if !self.screen_on {
                self.set_screen(true);
            }
            let label = self.text(LOW_BATTERY);
            dialog::draw(&mut self.pack, label.as_slice());
            clock::delay_ms(LOW_BATTERY_MS);
            self.power_off();
        }
    }

    /// Vrai une fois quand le câble USB vient d'être branché.
    pub fn usb_plugged(&mut self) -> bool {
        // Version de diagnostic : le câble porte le port série (`tick`) ; l'écran USB s'ouvre
        // sur demande de la console (`disque`).
        if cfg!(feature = "etapes") {
            return core::mem::take(&mut self.usb_request);
        }
        let cable = usb::cable();
        let plugged = cable && !self.usb_cable;
        self.usb_cable = cable;
        plugged
    }

    /// Version `etapes` : ouvrir l'écran USB au prochain passage sur l'accueil.
    #[cfg_attr(not(feature = "etapes"), allow(dead_code))]
    pub fn request_usb(&mut self) {
        self.usb_request = true;
    }

    /// Ne plus dormir entre deux tours, ou de nouveau.
    pub fn stay_awake(&mut self, awake: bool) {
        self.awake = awake;
    }

    /// Après une session USB, le PC a pu tout changer : on relit les supports.
    pub fn storage_changed(&mut self) {
        self.drives = Drives::open();
        self.library_checked = false;
    }

    /// Vrai quand l'économiseur doit s'ouvrir : l'écran appelant le lance, et se redessine.
    pub fn saver_due(&self) -> bool {
        let delay = SAVER_DELAYS_MS[self.settings.get(Choice::ScreenSaver).min(SAVER_DELAYS_MS.len() - 1)];
        self.screen_on && delay != 0 && clock::now_ms().wrapping_sub(self.last_input) >= delay
    }

    /// Délai d'écran, économie d'énergie et minuterie d'arrêt.
    fn check_timers(&mut self) {
        let now = clock::now_ms();
        let screen_delay = SCREEN_DELAYS_MS[self.settings.get(Choice::ScreenOff).min(SCREEN_DELAYS_MS.len() - 1)];
        if self.screen_on && !self.keep_screen && screen_delay != u32::MAX && now.wrapping_sub(self.last_input) >= screen_delay {
            // La musique continue.
            self.set_screen(false);
        }
        if self.player.is_active() && !self.player.is_paused() {
            self.last_use = now;
        }
        // Version `etapes` : un PC qui a reconnu le port série se sert du lecteur. Sans cela,
        // l'économie d'énergie l'éteignait au milieu des essais, et câble branché il attendait
        // un appui long sur Marche, sourd à la console.
        if cfg!(feature = "etapes") && usb::enumerated() {
            self.last_use = now;
        }
        let save_delay = POWER_SAVE_MS[self.settings.get(Choice::PowerSave).min(POWER_SAVE_MS.len() - 1)];
        let idle = save_delay != 0 && now.wrapping_sub(self.last_use) >= save_delay;
        let timer_over = matches!(self.auto_off_at, Some(at) if now.wrapping_sub(at) as i32 >= 0);
        if idle || timer_over {
            self.power_off();
        }
    }

    /// Un long travail vient de finir (médiathèque) : les délais de veille repartent de
    /// maintenant, sinon l'écran s'éteindrait aussitôt.
    pub fn note_activity(&mut self) {
        self.last_input = clock::now_ms();
        self.last_use = self.last_input;
    }

    /// Oublie la touche encore enfoncée : son relâchement ne doit pas compter pour
    /// l'écran qui s'ouvre.
    /// Version `etapes` : garde l'écran allumé (vrai), et le rallume au besoin.
    #[cfg(feature = "etapes")]
    pub fn keep_screen_on(&mut self, keep: bool) {
        self.keep_screen = keep;
        if keep && !self.screen_on {
            self.set_screen(true);
        }
        self.last_input = clock::now_ms();
    }

    /// L'écran qui s'ouvre passe (vrai) ou non par le moteur de rendu. Rend l'ancienne valeur,
    /// à remettre en refermant l'écran.
    pub fn set_renderable(&mut self, renderable: bool) -> bool {
        self.capture_request = false;
        core::mem::replace(&mut self.renderable, renderable)
    }

    /// Version `etapes` : demande à l'écran en cours de se capturer. Faux s'il ne le sait pas.
    #[cfg(feature = "etapes")]
    pub fn request_capture(&mut self) -> bool {
        self.capture_request = self.renderable;
        self.renderable
    }

    #[cfg(feature = "etapes")]
    pub fn take_capture_request(&mut self) -> bool {
        core::mem::take(&mut self.capture_request)
    }

    pub fn absorb_keys(&mut self) {
        self.gestures.absorb();
        self.pending_gesture = None;
    }

    /// Texte dans la langue choisie.
    pub fn text(&self, text: Text) -> Label {
        #[cfg(feature = "etapes")]
        if text.0 == Text::DEBUG_MODE.0 {
            return Label::ascii(b"Mode debug");
        }
        texts::load(text, self.settings.language)
    }

    /// Barre du haut commune aux écrans de liste et de réglage.
    pub fn draw_status(&mut self, title: &[u16]) {
        status_bar::draw(&mut self.pack, self.settings.volume, title, self.player.is_active());
    }

    /// Fait avancer la lecture. Les écrans animés l'appellent dans leur boucle.
    pub fn tick(&mut self) {
        self.run_tasks(TICK_TASKS);
    }

    /// Passe chaque tâche de `tasks` qui est due, dans l'ordre de priorité.
    fn run_tasks(&mut self, tasks: Tasks) {
        for task in TASKS {
            if !tasks.has(task) || !self.exec.is_due(task) {
                continue;
            }
            let started = self.exec.begin();
            let next = self.run_task(task);
            self.exec.end(task, started, next);
        }
    }

    /// Un passage d'une tâche.
    fn run_task(&mut self, task: Task) -> Next {
        match task {
            Task::Console => {
                // Version de diagnostic : le câble USB sert au port série des relevés.
                #[cfg(feature = "etapes")]
                {
                    if usb::cable() && !usb::started() {
                        usb::start(usb::Mode::Serial);
                    }
                    usb::poll();
                    super::console::poll(self);
                }
                Next::Now
            }
            Task::Sound => {
                self.player.tick(&mut self.drives, &mut self.settings);
                Next::Now
            }
            Task::Keys => {
                if self.pending_gesture.is_none() {
                    self.pending_gesture = self.gestures.poll();
                }
                Next::Now
            }
            Task::Bluetooth => {
                self.bluetooth.poll();
                self.follow_bluetooth();
                if self.bluetooth.idle_too_long() {
                    // Personne à qui envoyer le son : on coupe le module, et le réglage suit,
                    // pour ne pas le rallumer au prochain démarrage.
                    self.bluetooth.power(false);
                    self.settings.set(Choice::Bluetooth, BLUETOOTH_OFF);
                    self.settings.save();
                }
                Next::Now
            }
            Task::Timers => {
                self.check_timers();
                Next::After(TIMERS_EVERY_MS)
            }
            Task::Battery => {
                self.check_battery();
                Next::After(BATTERY_EVERY_MS)
            }
            Task::Cover => {
                if self.player.step_cover(&mut self.drives) {
                    Next::Now
                } else {
                    Next::After(COVER_IDLE_MS)
                }
            }
        }
    }

    /// Suit le casque : le son part vers lui, et ses boutons commandent la lecture.
    fn follow_bluetooth(&mut self) {
        let connected = self.bluetooth.connected().is_some();
        let paused = self.player.is_paused() || !self.player.is_active();
        if connected != self.routed_to_headset {
            self.routed_to_headset = connected;
            output::route_to_bluetooth(connected, paused, &self.settings);
            self.headset_paused = paused;
            if let Some(device) = self.bluetooth.connected() {
                self.settings.paired = Some(Paired { address: device.address, name: device.name });
                self.settings.save();
            }
        }
        if connected && paused != self.headset_paused {
            output::bluetooth_pause(paused, &self.settings);
        }
        self.headset_paused = paused;
        match self.bluetooth.take_headset() {
            Some(Headset::Previous) => self.player.send(Command::Previous),
            Some(Headset::Next) => self.player.send(Command::Next),
            // Le casque dit ce qu'il veut, lecture ou pause : on ne bascule que si besoin. Une
            // bascule à chaque trame mettait en pause un « lecture » reçu en lisant déjà.
            Some(Headset::Play) if self.player.is_paused() => self.player.send(Command::TogglePause),
            Some(Headset::Pause) if !self.player.is_paused() => self.player.send(Command::TogglePause),
            Some(Headset::Play | Headset::Pause) => {}
            None => {}
        }
    }

    /// Charge un dossier en laissant jouer la musique.
    pub fn load_folder(&mut self, drive: crate::engine::storage::drives::Drive, cluster: u32) -> Folder {
        let mut folder = Folder::open(cluster);
        while let Some(volume) = self.drives.volume(drive) {
            if folder.step(volume) {
                break;
            }
            self.tick();
        }
        folder
    }

    /// Lance le fichier `cursor` d'un dossier. Avec l'option « dossier suivant », la file couvre
    /// tous les dossiers du support, comme sur le firmware d'origine.
    pub fn play_from_folder(&mut self, folder: &Folder, location: Location, cursor: usize) {
        if self.settings.get(Choice::NextFolder) != FOLDER_SKIP_ON {
            return self.player.play_folder(&mut self.drives, &mut self.settings, folder, location, cursor);
        }
        let wanted = TrackRef { drive: location.drive, folder: folder.cluster(), offset: folder.audio_offsets().nth(folder.audio_rank(cursor)).unwrap_or(0) };
        let Some(root) = self.drives.volume(location.drive).map(|volume| volume.root()) else { return };
        self.player.clear_queue();
        let mut pending = [0u32; MAX_PENDING_FOLDERS];
        pending[0] = root;
        let mut count = 1;
        let mut rank = 0;
        let mut queued = 0;
        while count > 0 {
            count -= 1;
            let current = self.load_folder(location.drive, pending[count]);
            for offset in current.audio_offsets() {
                let track = TrackRef { drive: location.drive, folder: current.cluster(), offset };
                if track == wanted {
                    rank = queued;
                }
                self.player.enqueue(track);
                queued += 1;
            }
            // À rebours : la pile rend les dossiers dans l'ordre de la liste.
            for index in (0..current.len()).rev() {
                if current.kind(index) != Some(Kind::Directory) || count == MAX_PENDING_FOLDERS {
                    continue;
                }
                if let Some(entry) = self.drives.volume(location.drive).and_then(|volume| current.get(volume, index)) {
                    pending[count] = entry.cluster;
                    count += 1;
                }
            }
        }
        self.player.play_queue(&mut self.drives, &mut self.settings, Origin::Folder, rank);
        self.player.set_location(location);
    }

    fn power_off(&mut self) -> ! {
        self.player.remember_position(&mut self.settings);
        self.settings.clock_seconds = self.wall_clock.seconds();
        self.player.stop();
        self.settings.save();
        background::draw(&mut self.pack, Image::Goodbye);
        clock::delay_ms(GOODBYE_MS);
        power::off();
    }

    /// Écran éteint : Plus et Moins font ce que l'écran de lecture en ferait (volume sans
    /// ouvrir d'écran, morceau suivant ou précédent, avance rapide), Lecture met en pause.
    /// Menu et Retour ne font rien : on ne navigue pas à l'aveugle.
    fn pocket(&mut self, gesture: Gesture) {
        use crate::ui::controls::{self, Action, Press};
        let (press, key) = match gesture {
            Gesture::Click(Key::Play) => return self.player.send(Command::TogglePause),
            Gesture::Click(key @ (Key::Plus | Key::Minus)) => (Press::Click, key),
            Gesture::DoubleClick(key @ (Key::Plus | Key::Minus)) => (Press::Double, key),
            Gesture::Long(key @ (Key::Plus | Key::Minus)) => (Press::Long, key),
            Gesture::Repeat(key @ (Key::Plus | Key::Minus)) if controls::action(self, Press::Long) == Action::Seek => {
                let mut seeking = self.pocket_seek;
                controls::seek_step(self, &mut seeking, key == Key::Minus);
                self.pocket_seek = seeking;
                return;
            }
            Gesture::LongEnd(Key::Plus | Key::Minus) if controls::action(self, Press::Long) == Action::Seek => {
                let mut seeking = self.pocket_seek;
                controls::end_seek(self, &mut seeking);
                self.pocket_seek = seeking;
                return;
            }
            _ => return,
        };
        let plus_key = key == Key::Plus;
        match controls::action(self, press) {
            Action::ShowVolume | Action::StepVolume => crate::ui::screens::volume::step_blind(self, plus_key),
            Action::ChangeTrack => controls::change_track(self, plus_key),
            Action::Seek => self.player.send(Command::Hold(true)),
        }
    }

    /// Prochain geste. Le bouton marche est traité ici, pour tous les écrans : un clic
    /// éteint ou rallume l'écran, un appui long éteint le lecteur.
    pub fn gesture(&mut self) -> Option<Gesture> {
        self.run_tasks(Tasks::ALL);
        let Some(gesture) = self.pending_gesture.take() else {
            if !self.player.is_busy() && !self.awake {
                self.exec.sleep();
            }
            return None;
        };
        self.last_input = clock::now_ms();
        self.last_use = self.last_input;
        match gesture {
            Gesture::Long(Key::Power) => self.power_off(),
            Gesture::Click(Key::Power) => {
                self.set_screen(!self.screen_on);
                None
            }
            Gesture::Down(Key::Power) | Gesture::LongEnd(Key::Power) | Gesture::Repeat(Key::Power) => None,
            // Écran éteint, aucun écran ne reçoit les touches : elles pilotent la musique,
            // quel que soit l'écran d'avant. Seul le bouton marche rallume.
            _ if !self.screen_on => {
                self.pocket(gesture);
                None
            }
            _ => Some(gesture),
        }
    }

    /// Prochain appui pour les listes et les menus. Comme sur le firmware d'origine, une
    /// touche agit quand on la relâche ; maintenue au-delà de l'appui long, elle ne fait plus
    /// rien au relâchement, mais plus et moins se répètent toutes les 100 ms.
    ///
    /// Retour maintenu ramène à l'accueil : chaque liste et chaque menu reçoit alors Retour,
    /// jusqu'à ce que l'accueil reprenne la main avec `take_go_home`.
    pub fn key(&mut self) -> Option<Key> {
        if self.go_home {
            return Some(Key::Back);
        }
        match self.gesture()? {
            Gesture::Long(Key::Back) => {
                self.go_home = true;
                Some(Key::Back)
            }
            Gesture::Tap(key) | Gesture::DoubleClick(key) | Gesture::Repeat(key @ (Key::Plus | Key::Minus)) => Some(key),
            // Pour plus et moins, le `Tap` a déjà servi.
            Gesture::Click(key) if !matches!(key, Key::Plus | Key::Minus) => Some(key),
            _ => None,
        }
    }

    /// Laisse passer `duration_ms`, musique comprise. Les touches sont ignorées.
    pub fn wait_ms(&mut self, duration_ms: u32) {
        let start = clock::now_ms();
        while clock::now_ms().wrapping_sub(start) < duration_ms {
            self.gesture();
        }
    }

    /// Pose une question. Annuler est choisi au départ, et Retour vaut Annuler.
    pub fn confirm(&mut self, question: Text) -> bool {
        self.confirm_over(question, |_| {})
    }

    /// Redessine l'écran en cours avec `redraw`, assombri de `shift` bits, comme le
    /// firmware d'origine sous ses fenêtres.
    pub fn dim_screen(&mut self, shift: u8, redraw: impl FnOnce(&mut Context)) {
        display::set_dim(shift);
        redraw(self);
        display::set_dim(0);
    }

    /// Comme `confirm`, sur l'écran en cours assombri. Menu abandonne aussi.
    pub fn confirm_over(&mut self, question: Text, redraw: impl FnOnce(&mut Context)) -> bool {
        self.dim_screen(QUESTION_DIM, redraw);
        let (question, yes, no) = (self.text(question), self.text(CONFIRM), self.text(CANCEL));
        let mut confirm = false;
        loop {
            dialog::draw_question(&mut self.pack, question.as_slice(), yes.as_slice(), no.as_slice(), confirm);
            match self.wait_key() {
                Key::Plus | Key::Minus => confirm = !confirm,
                Key::Play => return confirm,
                Key::Back | Key::Menu => return false,
                _ => {}
            }
        }
    }

    /// Message dans une fenêtre, sur l'écran en cours assombri, pendant `duration_ms`.
    pub fn message_over(&mut self, message: Text, duration_ms: u32, redraw: impl FnOnce(&mut Context)) {
        self.dim_screen(MESSAGE_DIM, redraw);
        let label = self.text(message);
        dialog::draw(&mut self.pack, label.as_slice());
        self.wait_ms(duration_ms);
    }

    /// Si le dernier lancement a passé un fichier illisible, l'annonce comme le firmware
    /// d'origine : `redraw` redessine l'écran en cours, qui sert de fond assombri, puis
    /// « Format non pris en charge » reste une seconde, lecture suspendue.
    pub fn report_unreadable(&mut self, redraw: impl FnOnce(&mut Context)) {
        if !self.player.take_unreadable() {
            return;
        }
        self.player.send(Command::Hold(true));
        self.message_over(Text::UNSUPPORTED, UNSUPPORTED_MS, redraw);
        self.player.send(Command::Hold(false));
    }

    /// Attend un appui, quel qu'il soit.
    pub fn wait_key(&mut self) -> Key {
        loop {
            if let Some(key) = self.key() {
                return key;
            }
        }
    }
}
