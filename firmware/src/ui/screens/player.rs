//! Écran de lecture. La lecture elle-même est dans `engine::playback::player` : cet écran
//! l'affiche et lui transmet les touches.
//!
//! Plus et moins dépendent du mode de touches, voir `Action`. Lecture met en pause, Menu
//! ouvre les réglages. L'appui long sur Menu ne fait rien : chez l'origine il ajoute aux
//! favoris, retirés de ce firmware, comme le cœur de l'écran. Choix voulu. Retour revient à la
//! liste, ou à l'accueil en appui long.
use super::clock as clock_screen;
use super::{menu, music_settings, usb, volume};
use crate::engine::events::Notice;
use crate::engine::playback::player::Command;
use crate::engine::storage::settings::Choice;
use crate::resources::glyphs::Font;
use crate::resources::texts::Label;
use crate::resources::{Image, Pack, Text};
use crate::ui::components::background::Backdrop;
use crate::ui::components::cover_art::CoverArt;
use crate::ui::components::format_line::FormatLine;
use crate::ui::components::lyrics_panel::LyricsPanel;
use crate::ui::components::marquee::{self, Background, Marquee, Zone};
use crate::ui::components::player_status::PlayerStatus;
use crate::ui::components::progress_bar::{self, ProgressBar};
use crate::ui::components::quality_badge::QualityBadge;
use crate::ui::components::reels::{self, ReelsView};
use crate::ui::components::status_bar::Edges;
use crate::ui::components::time_label::TimeLabel;
use crate::ui::components::track_counter::TrackCounter;
use crate::ui::context::Context;
use crate::ui::controls::{self, Action, Press};
use crate::ui::gestures::Gesture;
use crate::ui::navigator::{self, Event, Nav, Screen};
use crate::ui::render::{render_all, Component, Dirty, Layers};
use crate::ui::theme;
use minirust_sdk::clock;
use minirust_sdk::display::Rect;
use minirust_sdk::keys::Key;

const UNKNOWN: Text = Text(24);
const TIME_Y: u16 = 158;
const TIME_LEFT_X: u16 = 20;
const TIME_RIGHT_X: u16 = 262;
const STATE_X: u16 = 5;
const STATE_Y: u16 = 152;
const STATE_WIDTH: u16 = 12;
const STATE_HEIGHT: u16 = 13;
const MILLISECONDS: u32 = 1000;

const fn zone(x: u16, y: u16, width: u16, font: Font, centered: bool, background: Image) -> Zone {
    Zone { x, y, width, color: 0, font, centered, background: Background::Image(background) }
}

/// La couleur dépend du thème : elle n'est connue qu'à l'ouverture de l'écran.
fn colored(zone: Zone) -> Zone {
    Zone { color: theme::palette().player_text, ..zone }
}

/// Disposition de l'écran : avec les bobines, ou avec la pochette.
struct Layout {
    background: Image,
    title: Zone,
    artist: Zone,
    album: Zone,
    genre: Zone,
    cover: bool,
}

const REELS_LAYOUT: Layout = Layout {
    background: Image::PlayerBackground,
    title: zone(30, 33, 260, Font::Ui, true, Image::PlayerBackground),
    artist: zone(50, 132, 68, Font::Small, false, Image::PlayerBackground),
    album: zone(134, 132, 69, Font::Small, false, Image::PlayerBackground),
    genre: zone(219, 132, 69, Font::Small, false, Image::PlayerBackground),
    cover: false,
};

const COVER_LAYOUT: Layout = Layout {
    background: Image::CoverBackground,
    title: zone(162, 28, 158, Font::Ui, true, Image::CoverBackground),
    artist: zone(198, 59, 120, Font::Small, false, Image::CoverBackground),
    album: zone(198, 81, 96, Font::Small, false, Image::CoverBackground),
    genre: zone(198, 104, 94, Font::Small, false, Image::CoverBackground),
    cover: true,
};

/// Valeur de l'option « pochette » quand elle est active.
const COVER_ON: usize = 0;

/// Pourquoi on quitte l'écran.
pub enum Exit {
    List,
    Home,
}

/// Le texte d'un tag, ou « Inconnu » s'il manque.
fn or_unknown(ctx: &Context, value: Label) -> Label {
    if value.is_empty() {
        ctx.text(UNKNOWN)
    } else {
        value
    }
}

/// L'icône lecture ou pause, en bas à gauche.
struct StateIcon {
    paused: bool,
}

impl Component for StateIcon {
    fn area(&self) -> Rect {
        Rect::new(STATE_X, STATE_Y, STATE_WIDTH, STATE_HEIGHT)
    }

    fn draw(&self, pack: &mut Pack) {
        pack.draw(if self.paused { Image::PauseIcon } else { Image::PlayIcon }, STATE_X, STATE_Y);
    }
}

/// Ce que montre le flux en cours : format, badge et durée.
struct StreamParts {
    format: FormatLine,
    badge: QualityBadge,
    duration: TimeLabel,
}

/// L'écran de lecture : ses composants, et ce qui bouge.
struct PlayerScreen {
    layout: &'static Layout,
    /// Vrai si le panneau de paroles remplace les tags : pochette et paroles à la fois.
    panel: bool,
    backdrop: Backdrop,
    edges: Edges,
    counter: TrackCounter,
    status: PlayerStatus,
    title: Marquee,
    artist: Marquee,
    album: Marquee,
    genre: Marquee,
    reels: ReelsView,
    stream: Option<StreamParts>,
    lyrics: LyricsPanel,
    state: StateIcon,
    cover: CoverArt,
    progress: ProgressBar,
    position: TimeLabel,
    /// Ligne de paroles affichée (panneau, ou à la place du titre).
    lyric: Option<usize>,
    next_step: u32,
    shown_second: u32,
    /// Position pendant un appui long, en millisecondes.
    seeking: Option<i32>,
    serial: u32,
    was_on: bool,
    exit: Option<Exit>,
}

impl PlayerScreen {
    fn new(ctx: &mut Context) -> PlayerScreen {
        let digit_height = ctx.pack.size(Image::SmallDigit(0)).map_or(0, |size| size.1);
        let mut screen = PlayerScreen {
            layout: &REELS_LAYOUT,
            panel: false,
            backdrop: Backdrop(REELS_LAYOUT.background),
            edges: Edges,
            counter: TrackCounter { current: 0, total: 0, height: digit_height },
            status: PlayerStatus::of(&ctx.settings, &ctx.player),
            title: Marquee::new(REELS_LAYOUT.title, Label::EMPTY),
            artist: Marquee::new(REELS_LAYOUT.artist, Label::EMPTY),
            album: Marquee::new(REELS_LAYOUT.album, Label::EMPTY),
            genre: Marquee::new(REELS_LAYOUT.genre, Label::EMPTY),
            reels: ReelsView { reels: reels::Reels::new(), size: ctx.pack.size(Image::Reel(0)).unwrap_or((0, 0)) },
            stream: None,
            lyrics: LyricsPanel { lines: [Label::EMPTY; 3], size: ctx.pack.size(Image::CoverPanelBlank).unwrap_or((0, 0)) },
            state: StateIcon { paused: false },
            cover: CoverArt { size: None, blank: ctx.pack.size(Image::CoverBlank).unwrap_or((0, 0)) },
            progress: ProgressBar { done: 0, knob: ctx.pack.size(Image::ProgressKnob).unwrap_or((0, 0)) },
            position: TimeLabel { x: TIME_LEFT_X, y: TIME_Y, seconds: 0, height: digit_height },
            lyric: None,
            next_step: 0,
            shown_second: u32::MAX,
            seeking: None,
            serial: ctx.player.serial(),
            was_on: ctx.screen_on(),
            exit: None,
        };
        screen.rebuild(ctx, &mut Dirty::new());
        screen
    }

    /// Repart du morceau en cours : disposition, tags, bobines, et tout à redessiner. La
    /// position d'un appui long en cours est gardée.
    fn rebuild(&mut self, ctx: &mut Context, dirty: &mut Dirty) {
        self.serial = ctx.player.serial();
        let tags = *ctx.player.tags();
        let layout = if ctx.settings.get(Choice::CoverArt) == COVER_ON { &COVER_LAYOUT } else { &REELS_LAYOUT };
        self.layout = layout;
        self.panel = layout.cover && ctx.player.has_lyrics();
        self.backdrop = Backdrop(layout.background);
        self.title = Marquee::new(colored(layout.title), tags.title);
        self.artist = Marquee::new(colored(layout.artist), or_unknown(ctx, tags.artist));
        self.album = Marquee::new(colored(layout.album), or_unknown(ctx, tags.album));
        self.genre = Marquee::new(colored(layout.genre), or_unknown(ctx, tags.genre));
        self.reels.reels = reels::Reels::new();
        self.next_step = clock::now_ms() + marquee::STEP_MS;
        self.lyric = None;
        self.redraw(ctx, dirty);
    }

    /// Retour d'un autre écran : c'est lui qui a reçu les événements. Si le morceau a changé
    /// entre-temps, l'écran repart du nouveau ; sinon tout est redessiné tel quel.
    fn resync(&mut self, ctx: &mut Context, dirty: &mut Dirty) {
        if ctx.player.serial() != self.serial {
            return self.rebuild(ctx, dirty);
        }
        self.redraw(ctx, dirty);
    }

    /// Tout est à redessiner, dans l'état où l'écran en est.
    fn redraw(&mut self, ctx: &mut Context, dirty: &mut Dirty) {
        let (current, total) = ctx.player.counter();
        self.counter.current = current;
        self.counter.total = total;
        self.status = PlayerStatus::of(&ctx.settings, &ctx.player);
        self.stream = ctx.player.stream().map(|stream| StreamParts {
            format: FormatLine::of(stream, self.layout.cover),
            badge: QualityBadge::of(&mut ctx.pack, stream, self.layout.cover),
            duration: TimeLabel { x: TIME_RIGHT_X, y: TIME_Y, seconds: stream.duration_ms() / MILLISECONDS, height: self.position.height },
        });
        if self.panel {
            let line = ctx.player.lyric_line();
            self.lyrics.lines = panel_lines(ctx, line);
            self.lyric = line;
        }
        self.state.paused = ctx.player.is_paused();
        self.cover.size = if self.layout.cover { ctx.player.cover_size() } else { None };
        self.shown_second = u32::MAX;
        dirty.add(Rect::SCREEN);
    }

    /// Ce qui bouge avec le temps : textes qui défilent, paroles, temps. Les bobines se
    /// dessinent elles-mêmes, d'une image à la suivante. Pochette, pause et changement de
    /// morceau arrivent par événement (`notice`).
    fn animate(&mut self, ctx: &mut Context, dirty: &mut Dirty) {
        if !self.layout.cover && !ctx.player.is_paused() && self.seeking.is_none() {
            self.reels.reels.tick(&mut ctx.pack);
        }
        let now = clock::now_ms();
        if now.wrapping_sub(self.next_step) as i32 >= 0 {
            self.next_step = now + marquee::STEP_MS;
            let texts: [&mut Marquee; 4] = [&mut self.title, &mut self.artist, &mut self.album, &mut self.genre];
            for (i, text) in texts.into_iter().enumerate() {
                if i > 0 && self.panel {
                    break;
                }
                if text.advance() {
                    dirty.add(text.area());
                }
            }
        }
        self.show_lyric(ctx, dirty);
        self.show_position(ctx, dirty);
    }

    /// La ligne de paroles du moment : dans le panneau avec une pochette, sinon à la place
    /// du titre.
    fn show_lyric(&mut self, ctx: &mut Context, dirty: &mut Dirty) {
        let line = ctx.player.lyric_line();
        if line == self.lyric {
            return;
        }
        self.lyric = line;
        if self.panel {
            self.lyrics.lines = panel_lines(ctx, line);
            dirty.add(self.lyrics.area());
            return;
        }
        let Some(line) = line else { return };
        self.title = Marquee::new(colored(self.layout.title), ctx.player.lyric_text(&mut ctx.drives, line));
        dirty.add(self.title.area());
    }

    /// Le temps et la barre, à chaque nouvelle seconde.
    fn show_position(&mut self, ctx: &mut Context, dirty: &mut Dirty) {
        let Some(stream) = ctx.player.stream() else { return };
        let position = self.seeking.map_or(stream.position_ms(), |ms| ms as u32);
        let duration = stream.duration_ms().max(1);
        let second = position / MILLISECONDS;
        if second == self.shown_second {
            return;
        }
        self.shown_second = second;
        self.progress.done = (position as u64 * progress_bar::WIDTH as u64 / duration as u64) as u16;
        self.position.seconds = second;
        dirty.add(self.progress.area());
        dirty.add(self.position.area());
    }


    /// Clic ou double clic sur plus ou moins.
    fn press(&mut self, ctx: &mut Context, action: Action, plus_key: bool, dirty: &mut Dirty) {
        match action {
            Action::ChangeTrack => controls::change_track(ctx, plus_key),
            // Écran éteint, l'écran de volume serait invisible : la touche règle le volume
            // directement, comme sur le firmware d'origine.
            Action::ShowVolume | Action::StepVolume if !ctx.screen_on() => volume::step_blind(ctx, plus_key),
            Action::ShowVolume | Action::StepVolume => {
                volume::run(ctx, (action == Action::StepVolume).then_some(plus_key));
                self.resync(ctx, dirty);
            }
            Action::Seek => {}
        }
    }
}

/// Les trois lignes du panneau autour de `line`. Sans ligne, seule la première est annoncée.
fn panel_lines(ctx: &mut Context, line: Option<usize>) -> [Label; 3] {
    let mut text_of = |index: Option<usize>| match index {
        Some(index) if index < ctx.player.lyric_count() => ctx.player.lyric_text(&mut ctx.drives, index),
        _ => Label::EMPTY,
    };
    let (previous, current) = (text_of(line.and_then(|l| l.checked_sub(1))), text_of(line));
    [previous, current, text_of(Some(line.map_or(0, |l| l + 1)))]
}

impl Layers for PlayerScreen {
    fn layers(&self, visit: &mut dyn FnMut(&dyn Component)) {
        visit(&self.backdrop);
        visit(&self.edges);
        visit(&self.counter);
        visit(&self.status);
        visit(&self.title);
        if !self.panel {
            visit(&self.artist);
            visit(&self.album);
            visit(&self.genre);
        }
        // Le fond avec pochette porte déjà le disque, gardé si le morceau n'en a pas.
        if !self.layout.cover {
            visit(&self.reels);
        }
        if let Some(parts) = &self.stream {
            if !self.panel {
                visit(&parts.format);
                visit(&parts.badge);
            }
            visit(&parts.duration);
        }
        if self.panel {
            visit(&self.lyrics);
        }
        visit(&self.state);
        visit(&self.cover);
        visit(&self.progress);
        visit(&self.position);
    }
}

impl Screen for PlayerScreen {
    fn event(&mut self, ctx: &mut Context, event: Event, dirty: &mut Dirty) -> Nav {
        if ctx.saver_due() {
            clock_screen::run(ctx);
            self.resync(ctx, dirty);
            return Nav::Stay;
        }
        if ctx.usb_plugged() {
            usb::run(ctx);
            if !ctx.player.is_active() {
                self.exit = Some(Exit::Home);
                return Nav::Close;
            }
            self.resync(ctx, dirty);
            return Nav::Stay;
        }
        // Retour maintenu dans un écran ouvert d'ici, réglages ou volume.
        if ctx.take_go_home() {
            self.exit = Some(Exit::Home);
            return Nav::Close;
        }
        // Écran éteint, rien ne se dessine (voir `navigator`) ; au rallumage, l'écran repart
        // du morceau en cours.
        let on = ctx.screen_on();
        if on && !self.was_on {
            self.rebuild(ctx, dirty);
        }
        self.was_on = on;
        // Morceau suivant ou précédent illisible : message sur l'écran de lecture assombri,
        // avant de montrer celui qui a pu démarrer.
        ctx.report_unreadable(|ctx| render_all(&*self, &mut ctx.pack));
        if !ctx.player.is_active() {
            self.exit = Some(Exit::List);
            return Nav::Close;
        }
        if let Event::Notice(notice) = event {
            match notice {
                // Publié au lancement du morceau, il peut arriver après l'ouverture de cet écran,
                // qui montre déjà ce morceau.
                Notice::TrackChanged if ctx.player.serial() != self.serial => self.rebuild(ctx, dirty),
                Notice::CoverReady if self.layout.cover => {
                    self.cover.size = ctx.player.cover_size();
                    dirty.add(self.cover.area());
                }
                Notice::PauseChanged => {
                    self.state.paused = ctx.player.is_paused();
                    dirty.add(self.state.area());
                }
                _ => {}
            }
            return Nav::Stay;
        }
        if let Event::Gesture(gesture) = event {
            match gesture {
                Gesture::Click(Key::Play) => ctx.player.send(Command::TogglePause),
                Gesture::Click(key @ (Key::Plus | Key::Minus)) => self.press(ctx, controls::action(ctx, Press::Click), key == Key::Plus, dirty),
                Gesture::DoubleClick(key @ (Key::Plus | Key::Minus)) => self.press(ctx, controls::action(ctx, Press::Double), key == Key::Plus, dirty),
                Gesture::Long(key @ (Key::Plus | Key::Minus)) => match controls::action(ctx, Press::Long) {
                    Action::Seek => ctx.player.send(Command::Hold(true)),
                    _ => controls::change_track(ctx, key == Key::Plus),
                },
                Gesture::Repeat(key @ (Key::Plus | Key::Minus)) if controls::action(ctx, Press::Long) == Action::Seek => controls::seek_step(ctx, &mut self.seeking, key == Key::Minus),
                Gesture::LongEnd(Key::Plus | Key::Minus) => controls::end_seek(ctx, &mut self.seeking),
                Gesture::Click(Key::Menu) => {
                    menu::run(ctx, Text::MUSIC_SETTINGS, music_settings::ITEMS);
                    ctx.absorb_keys();
                    ctx.player.reload_extras(&mut ctx.drives, &ctx.settings);
                    self.rebuild(ctx, dirty);
                }
                Gesture::Click(Key::Back) => {
                    self.exit = Some(Exit::List);
                    return Nav::Close;
                }
                Gesture::Long(Key::Back) => {
                    self.exit = Some(Exit::Home);
                    return Nav::Close;
                }
                _ => {}
            }
        }
        if on {
            self.animate(ctx, dirty);
        }
        Nav::Stay
    }
}

/// Affiche la lecture en cours, jusqu'à ce qu'on quitte l'écran ou que la lecture cesse.
pub fn run(ctx: &mut Context) -> Exit {
    ctx.absorb_keys();
    // Un échec survenu hors de cet écran, pendant les menus, passe sans message.
    ctx.player.take_unreadable();
    let mut screen = PlayerScreen::new(ctx);
    navigator::run(ctx, &mut screen);
    screen.exit.unwrap_or(Exit::List)
}
