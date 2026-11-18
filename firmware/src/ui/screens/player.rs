//! Écran de lecture. La lecture elle-même est dans `engine::playback::player` : cet écran
//! l'affiche et lui transmet les touches.
//!
//! Plus et moins dépendent du mode de touches, voir `Action`. Lecture met en pause, Menu
//! ouvre les réglages. L'appui long sur Menu ne fait rien : chez l'origine il ajoute aux
//! favoris, retirés de ce firmware, comme le cœur de l'écran. Choix voulu. Retour revient à la
//! liste, ou à l'accueil en appui long.
use crate::engine::profile::{self, Part};
use super::clock as clock_screen;
use super::{menu, music_settings, usb, volume};
use crate::engine::storage::settings::Choice;
use crate::resources::glyphs::Font;
use crate::resources::texts::Label;
use crate::resources::{Image, Pack, Text};
use crate::ui::components::marquee::{self, Background, Marquee, Zone};
use crate::ui::components::{background, cover_art, format_line, lyrics_panel, player_status, progress_bar, quality_badge, reels, status_bar, time_label, track_counter};
use crate::ui::context::Context;
use crate::ui::gestures::Gesture;
use crate::ui::theme;
use echo_sdk::clock;
use echo_sdk::keys::Key;

const UNKNOWN: Text = Text(24);
const TIME_Y: u16 = 158;
const TIME_LEFT_X: u16 = 20;
const TIME_RIGHT_X: u16 = 262;
const STATE_X: u16 = 5;
const STATE_Y: u16 = 152;
const STATE_WIDTH: u16 = 12;
const STATE_HEIGHT: u16 = 13;
/// Avance ou recul à chaque répétition d'un appui long.
const SEEK_STEP_MS: i32 = 8000;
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

/// Ce que font les touches plus et moins. La touche plus vise le morceau précédent et le
/// retour en arrière, la touche moins le contraire.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    /// Ouvre l'écran de volume sans rien changer.
    ShowVolume,
    /// Ouvre l'écran de volume et applique la touche.
    StepVolume,
    ChangeTrack,
    Seek,
}

/// Modes de touches, dans l'ordre des options : clic, double clic et appui long.
const KEY_MODES: [[Action; 3]; 3] = [
    [Action::ShowVolume, Action::ChangeTrack, Action::Seek],
    [Action::ChangeTrack, Action::ShowVolume, Action::Seek],
    [Action::StepVolume, Action::StepVolume, Action::ChangeTrack],
];
const ON_CLICK: usize = 0;
const ON_DOUBLE: usize = 1;
const ON_LONG: usize = 2;

/// Pourquoi on quitte l'écran.
pub enum Exit {
    List,
    Home,
}

/// Ce qui bouge à l'écran, et ce qui y est affiché.
struct View {
    layout: &'static Layout,
    /// Vrai si le panneau de paroles remplace les tags : pochette et paroles à la fois.
    panel: bool,
    /// État lecture ou pause à l'écran : le casque peut le changer sans passer par ici.
    paused: bool,
    /// Vrai une fois la pochette à l'écran.
    cover_drawn: bool,
    title: Marquee,
    /// Ligne de paroles affichée à la place du titre.
    lyric: Option<usize>,
    artist: Marquee,
    album: Marquee,
    genre: Marquee,
    reels: reels::Reels,
    next_step: u32,
    shown_second: u32,
    /// Position pendant un appui long, en millisecondes.
    seeking: Option<i32>,
}

/// Le texte d'un tag, ou « Inconnu » s'il manque.
fn or_unknown(ctx: &Context, value: crate::resources::texts::Label) -> crate::resources::texts::Label {
    if value.is_empty() {
        ctx.text(UNKNOWN)
    } else {
        value
    }
}

impl View {
    fn new(ctx: &Context) -> View {
        let tags = *ctx.player.tags();
        let layout = if ctx.settings.get(Choice::CoverArt) == COVER_ON { &COVER_LAYOUT } else { &REELS_LAYOUT };
        View {
            layout,
            panel: layout.cover && ctx.player.has_lyrics(),
            paused: ctx.player.is_paused(),
            cover_drawn: false,
            title: Marquee::new(colored(layout.title), tags.title),
            lyric: None,
            artist: Marquee::new(colored(layout.artist), or_unknown(ctx, tags.artist)),
            album: Marquee::new(colored(layout.album), or_unknown(ctx, tags.album)),
            genre: Marquee::new(colored(layout.genre), or_unknown(ctx, tags.genre)),
            reels: reels::Reels::new(),
            next_step: clock::now_ms() + marquee::STEP_MS,
            shown_second: u32::MAX,
            seeking: None,
        }
    }

    fn draw_texts(&self, pack: &mut Pack) {
        self.title.draw(pack);
        if self.panel {
            return;
        }
        self.artist.draw(pack);
        self.album.draw(pack);
        self.genre.draw(pack);
    }

    fn step_texts(&mut self, pack: &mut Pack) {
        let now = clock::now_ms();
        if now.wrapping_sub(self.next_step) as i32 >= 0 {
            self.next_step = now + marquee::STEP_MS;
            self.title.step(pack);
            if self.panel {
                return;
            }
            self.artist.step(pack);
            self.album.step(pack);
            self.genre.step(pack);
        }
    }
}

fn draw_state(ctx: &mut Context, background: Image) {
    let icon = if ctx.player.is_paused() { Image::PauseIcon } else { Image::PlayIcon };
    ctx.pack.draw_part(background, STATE_X, STATE_Y, STATE_WIDTH, STATE_HEIGHT);
    ctx.pack.draw(icon, STATE_X, STATE_Y);
}

fn draw_screen(ctx: &mut Context, view: &mut View) {
    let (current, total) = ctx.player.counter();
    let layout = view.layout;
    background::draw(&mut ctx.pack, layout.background);
    status_bar::draw_edges(&mut ctx.pack, ctx.settings.volume, true);
    track_counter::draw(&mut ctx.pack, current, total);
    player_status::draw(&mut ctx.pack, &ctx.settings);
    view.draw_texts(&mut ctx.pack);
    // Le fond avec pochette porte déjà le disque, gardé si le morceau n'en a pas.
    view.cover_drawn = false;
    if !layout.cover {
        view.reels.draw(&mut ctx.pack);
    }
    if let Some(stream) = ctx.player.stream() {
        if !view.panel {
            format_line::draw(stream, layout.cover);
            quality_badge::draw(&mut ctx.pack, stream, layout.cover);
        }
        time_label::draw(&mut ctx.pack, TIME_RIGHT_X, TIME_Y, stream.duration_ms() / MILLISECONDS);
    }
    if view.panel {
        let line = ctx.player.lyric_line();
        draw_panel(ctx, line);
        view.lyric = line;
    }
    draw_state(ctx, layout.background);
    view.shown_second = u32::MAX;
}

/// Panneau de paroles autour de la ligne `line`. Sans ligne, seule la première est annoncée.
fn draw_panel(ctx: &mut Context, line: Option<usize>) {
    let mut text_of = |index: Option<usize>| match index {
        Some(index) if index < ctx.player.lyric_count() => ctx.player.lyric_text(&mut ctx.drives, index),
        _ => Label::EMPTY,
    };
    let (previous, current) = (text_of(line.and_then(|l| l.checked_sub(1))), text_of(line));
    let next = text_of(Some(line.map_or(0, |l| l + 1)));
    lyrics_panel::draw(&mut ctx.pack, &previous, &current, &next);
}

/// Montre la ligne de paroles du moment : dans le panneau avec une pochette, sinon à la
/// place du titre.
fn show_lyric(ctx: &mut Context, view: &mut View) {
    let line = ctx.player.lyric_line();
    if line == view.lyric {
        return;
    }
    view.lyric = line;
    if view.panel {
        return draw_panel(ctx, line);
    }
    let Some(line) = line else { return };
    view.title = Marquee::new(colored(view.layout.title), ctx.player.lyric_text(&mut ctx.drives, line));
    view.title.draw(&mut ctx.pack);
}

/// Met à jour le temps et la barre, à chaque nouvelle seconde.
fn draw_position(ctx: &mut Context, view: &mut View) {
    let Some(stream) = ctx.player.stream() else { return };
    let position = view.seeking.map_or(stream.position_ms(), |ms| ms as u32);
    let duration = stream.duration_ms().max(1);
    let second = position / MILLISECONDS;
    if second == view.shown_second {
        return;
    }
    view.shown_second = second;
    let done = (position as u64 * progress_bar::WIDTH as u64 / duration as u64) as u16;
    progress_bar::draw(&mut ctx.pack, done);
    time_label::draw(&mut ctx.pack, TIME_LEFT_X, TIME_Y, second);
}

/// Un pas d'avance ou de recul pendant un appui long. Au-delà de la fin, on passe au
/// morceau suivant et l'appui continue dessus.
fn seek_step(ctx: &mut Context, view: &mut View, forward: bool) {
    let Some(stream) = ctx.player.stream() else { return };
    let duration = stream.duration_ms() as i32;
    let start = stream.position_ms() as i32;
    let at = view.seeking.unwrap_or(start) + if forward { SEEK_STEP_MS } else { -SEEK_STEP_MS };
    if at >= duration {
        view.seeking = Some(0);
        ctx.player.next(&mut ctx.drives, &mut ctx.settings);
        ctx.player.hold(true);
        return;
    }
    view.seeking = Some(at.max(0));
}

fn end_seek(ctx: &mut Context, view: &mut View) {
    if let Some(position) = view.seeking.take() {
        ctx.player.seek(position as u32);
    }
    ctx.player.hold(false);
}

fn change_track(ctx: &mut Context, plus_key: bool) {
    if plus_key {
        ctx.player.previous(&mut ctx.drives, &mut ctx.settings);
    } else {
        ctx.player.next(&mut ctx.drives, &mut ctx.settings);
    }
}

/// Clic ou double clic sur plus ou moins.
fn press(ctx: &mut Context, view: &mut View, action: Action, plus_key: bool) {
    match action {
        Action::ChangeTrack => change_track(ctx, plus_key),
        // Écran éteint, l'écran de volume serait invisible : la touche règle le volume
        // directement, comme sur le firmware d'origine.
        Action::ShowVolume | Action::StepVolume if !ctx.screen_on() => volume::step_blind(ctx, plus_key),
        Action::ShowVolume | Action::StepVolume => {
            volume::run(ctx, (action == Action::StepVolume).then_some(plus_key));
            draw_screen(ctx, view);
        }
        Action::Seek => {}
    }
}

fn key_mode(ctx: &Context) -> &'static [Action; 3] {
    &KEY_MODES[ctx.settings.get(Choice::KeyMode).min(KEY_MODES.len() - 1)]
}

/// Affiche la lecture en cours, jusqu'à ce qu'on quitte l'écran ou que la lecture cesse.
pub fn run(ctx: &mut Context) -> Exit {
    ctx.absorb_keys();
    // Un échec survenu hors de cet écran, pendant les menus, passe sans message.
    ctx.player.take_unreadable();
    let mut serial = ctx.player.serial();
    let mut view = View::new(ctx);
    draw_screen(ctx, &mut view);
    // Écran éteint, rien ne se dessine : ni temps, ni paroles, ni changement de morceau. Au
    // rallumage, tout est redessiné d'un coup.
    let mut was_on = ctx.screen_on();
    loop {
        if ctx.saver_due() {
            clock_screen::run(ctx);
            draw_screen(ctx, &mut view);
        }
        if ctx.usb_plugged() {
            usb::run(ctx);
            if !ctx.player.is_active() {
                return Exit::Home;
            }
            draw_screen(ctx, &mut view);
        }
        // Retour maintenu dans un écran ouvert d'ici, réglages ou volume.
        if ctx.take_go_home() {
            return Exit::Home;
        }
        let gesture = ctx.gesture();
        let on = ctx.screen_on();
        if on && !was_on {
            let seeking = view.seeking;
            view = View::new(ctx);
            view.seeking = seeking;
            draw_screen(ctx, &mut view);
        }
        was_on = on;
        // Morceau suivant ou précédent illisible : message sur l'écran de lecture assombri,
        // avant de montrer celui qui a pu démarrer.
        ctx.report_unreadable(|ctx| draw_screen(ctx, &mut view));
        if !ctx.player.is_active() {
            return Exit::List;
        }
        if ctx.player.serial() != serial {
            serial = ctx.player.serial();
            let seeking = view.seeking;
            view = View::new(ctx);
            view.seeking = seeking;
            if on {
                draw_screen(ctx, &mut view);
            }
        }
        match gesture {
            Some(Gesture::Click(Key::Play)) => {
                ctx.player.toggle_pause();
                if on {
                    draw_state(ctx, view.layout.background);
                }
            }
            Some(Gesture::Click(key @ (Key::Plus | Key::Minus))) => press(ctx, &mut view, key_mode(ctx)[ON_CLICK], key == Key::Plus),
            Some(Gesture::DoubleClick(key @ (Key::Plus | Key::Minus))) => press(ctx, &mut view, key_mode(ctx)[ON_DOUBLE], key == Key::Plus),
            Some(Gesture::Long(key @ (Key::Plus | Key::Minus))) => match key_mode(ctx)[ON_LONG] {
                Action::Seek => ctx.player.hold(true),
                _ => change_track(ctx, key == Key::Plus),
            },
            Some(Gesture::Repeat(key @ (Key::Plus | Key::Minus))) if key_mode(ctx)[ON_LONG] == Action::Seek => {
                seek_step(ctx, &mut view, key == Key::Minus);
            }
            Some(Gesture::LongEnd(Key::Plus | Key::Minus)) => end_seek(ctx, &mut view),
            Some(Gesture::Click(Key::Menu)) => {
                menu::run(ctx, Text::MUSIC_SETTINGS, music_settings::ITEMS);
                ctx.absorb_keys();
                ctx.player.reload_extras(&mut ctx.drives, &ctx.settings);
                view = View::new(ctx);
                draw_screen(ctx, &mut view);
            }
            Some(Gesture::Click(Key::Back)) => return Exit::List,
            Some(Gesture::Long(Key::Back)) => return Exit::Home,
            _ => {}
        }
        if on {
            if view.layout.cover {
                if let (false, Some((width, height))) = (view.cover_drawn, ctx.player.cover_size()) {
                    cover_art::draw(&mut ctx.pack, width, height);
                    view.cover_drawn = true;
                }
            } else if !ctx.player.is_paused() && view.seeking.is_none() {
                view.reels.tick(&mut ctx.pack);
            }
            let started = profile::begin();
            view.step_texts(&mut ctx.pack);
            profile::end(Part::Texts, started);
        }
        if ctx.player.is_paused() != view.paused {
            view.paused = ctx.player.is_paused();
            if on {
                draw_state(ctx, view.layout.background);
            }
        }
        if on {
            let started = profile::begin();
            show_lyric(ctx, &mut view);
            draw_position(ctx, &mut view);
            profile::end(Part::Position, started);
        }
    }
}
