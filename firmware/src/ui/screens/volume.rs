//! Écran de volume, ouvert depuis l'écran de lecture. Il se referme tout seul. Il sert aussi
//! à régler la limite de volume. Porté sur le moteur de rendu : chaque élément est un
//! composant, et un pas de volume ne redessine que ce qui change.
use crate::engine::playback::output::apply_volume;
use crate::engine::storage::settings::{Choice, MAX_VOLUME};
use crate::resources::glyphs::ROWS;
use crate::resources::texts::Label;
use crate::resources::{Image, Pack, Text};
use crate::ui::components::{background, status_bar, text, volume_gauge};
use crate::ui::context::Context;
use crate::ui::gestures::Gesture;
use crate::ui::navigator::{self, Event, Input, Nav, Screen};
use crate::ui::render::{Component, Dirty, Layers};
use crate::ui::theme;
use echo_sdk::clock;
use echo_sdk::display::Rect;
use echo_sdk::keys::Key;

const PLAYER_VOLUME: Text = Text(230);
/// Sans touche pendant ce temps, l'écran se referme.
const TIMEOUT_MS: u32 = 2000;
const TITLE_X: u16 = 60;
const TITLE_WIDTH: u16 = 200;
const TITLE_Y: u16 = 2;
const REEL_Y: u16 = 56;
const VOLUME_REEL_FRAMES: u8 = 5;
const LABEL_X: u16 = 110;
const LABEL_Y: u16 = 129;
const SPEAKER_WIDTH: u16 = 24;
const SPEAKER_HEIGHT: u16 = 20;

/// Vrai si l'option « inverser les touches de volume » est active.
fn swapped(ctx: &Context) -> bool {
    ctx.settings.get(Choice::VolumeKeys) != 0
}

/// Monte ou baisse le volume d'un pas, sans rien dessiner ; rend le nouveau niveau.
fn step(ctx: &mut Context, plus_key: bool) -> u8 {
    // Le réglage « inverser les touches de volume » échange leur sens.
    let up = plus_key != swapped(ctx);
    let limit = ctx.settings.volume_limit();
    let volume = &mut ctx.settings.volume;
    *volume = if up { (*volume + 1).min(limit) } else { volume.saturating_sub(1) };
    apply_volume(&ctx.settings);
    ctx.settings.volume
}

/// Écran éteint : un pas de volume, sans ouvrir l'écran, comme le firmware d'origine.
pub fn step_blind(ctx: &mut Context, plus_key: bool) {
    step(ctx, plus_key);
    ctx.settings.save();
}

/// Le fond, avec le haut-parleur repris du fond des listes (celui-ci ne l'a pas).
struct Backdrop;

impl Component for Backdrop {
    fn area(&self) -> Rect {
        Rect::SCREEN
    }

    fn draw(&self, pack: &mut Pack) {
        background::draw(pack, Image::VolumeBackground);
        pack.draw_part(Image::ListBackground, 0, 0, SPEAKER_WIDTH, SPEAKER_HEIGHT);
    }
}

/// Volume, casque, Bluetooth, carte et batterie, comme sur les autres écrans.
struct Edges {
    volume: u8,
    playing: bool,
}

impl Component for Edges {
    fn area(&self) -> Rect {
        status_bar::BAR
    }

    fn draw(&self, pack: &mut Pack) {
        status_bar::draw_edges(pack, self.volume, self.playing);
    }
}

struct Title {
    label: Label,
}

impl Component for Title {
    fn area(&self) -> Rect {
        Rect::new(TITLE_X, TITLE_Y, TITLE_WIDTH, ROWS as u16)
    }

    fn draw(&self, _pack: &mut Pack) {
        text::draw_centered(TITLE_X, TITLE_WIDTH, TITLE_Y, self.label.as_slice(), theme::palette().accent);
    }
}

/// Les bobines tournent avec le volume : une image par niveau, relevé sur le firmware d'origine.
struct Reel {
    level: u8,
    size: (u16, u16),
}

impl Component for Reel {
    fn area(&self) -> Rect {
        Rect::new(0, REEL_Y, self.size.0, self.size.1)
    }

    fn draw(&self, pack: &mut Pack) {
        pack.draw(Image::VolumeReel(self.level % VOLUME_REEL_FRAMES), 0, REEL_Y);
    }
}

/// Le fond porte « + VOL − » : cette image le remplace quand les touches sont inversées.
struct SwappedLabel {
    shown: bool,
    size: (u16, u16),
}

impl Component for SwappedLabel {
    fn area(&self) -> Rect {
        if self.shown { Rect::new(LABEL_X, LABEL_Y, self.size.0, self.size.1) } else { Rect::default() }
    }

    fn draw(&self, pack: &mut Pack) {
        pack.draw(Image::VolumeLabel, LABEL_X, LABEL_Y);
    }
}

struct Ticks {
    level: u8,
    swapped: bool,
}

impl Component for Ticks {
    fn area(&self) -> Rect {
        volume_gauge::TICKS
    }

    fn draw(&self, pack: &mut Pack) {
        volume_gauge::draw_ticks(pack, self.level, self.swapped);
    }
}

struct Value {
    level: u8,
    size: (u16, u16),
}

impl Component for Value {
    fn area(&self) -> Rect {
        volume_gauge::value_area(self.size)
    }

    fn draw(&self, pack: &mut Pack) {
        volume_gauge::draw_value(pack, self.level);
    }
}

/// Ce que l'écran règle.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Le volume, depuis l'écran de lecture : se referme seul.
    Player,
    /// La limite de volume, depuis les réglages.
    Limit,
}

struct VolumeScreen {
    mode: Mode,
    backdrop: Backdrop,
    edges: Edges,
    title: Title,
    reel: Reel,
    label: SwappedLabel,
    ticks: Ticks,
    value: Value,
    /// Dernière touche, pour la fermeture automatique.
    last_key: u32,
}

impl VolumeScreen {
    /// Il sert aussi à la limite de volume : `shown` est alors la limite.
    fn new(ctx: &mut Context, mode: Mode, title: Text, shown: u8) -> VolumeScreen {
        let swapped = swapped(ctx);
        let size = |ctx: &mut Context, image| ctx.pack.size(image).unwrap_or((0, 0));
        VolumeScreen {
            mode,
            backdrop: Backdrop,
            edges: Edges { volume: ctx.settings.volume, playing: ctx.player.is_active() },
            title: Title { label: ctx.text(title) },
            reel: Reel { level: shown, size: size(ctx, Image::VolumeReel(0)) },
            label: SwappedLabel { shown: swapped, size: size(ctx, Image::VolumeLabel) },
            ticks: Ticks { level: shown, swapped },
            value: Value { level: shown, size: size(ctx, Image::VolumeDigit(0)) },
            last_key: clock::now_ms(),
        }
    }

    /// Montre `level` : seuls bobine, graduations qui changent et chiffres sont à redessiner.
    fn show(&mut self, level: u8, dirty: &mut Dirty) {
        dirty.add(volume_gauge::changed_ticks(self.ticks.level, level, self.ticks.swapped));
        self.ticks.level = level;
        self.reel.level = level;
        self.value.level = level;
        dirty.add(self.reel.area());
        dirty.add(self.value.area());
    }

    /// Un pas de volume, depuis l'écran de lecture : la barre d'état suit.
    fn change(&mut self, ctx: &mut Context, plus_key: bool, dirty: &mut Dirty) {
        let volume = step(ctx, plus_key);
        self.edges.volume = volume;
        dirty.add(status_bar::volume_area(&mut ctx.pack));
        self.show(volume, dirty);
        self.last_key = clock::now_ms();
    }
}

impl Layers for VolumeScreen {
    fn layers(&self, visit: &mut dyn FnMut(&dyn Component)) {
        visit(&self.backdrop);
        visit(&self.edges);
        visit(&self.title);
        visit(&self.reel);
        visit(&self.label);
        visit(&self.ticks);
        visit(&self.value);
    }
}

impl Screen for VolumeScreen {
    fn input(&self) -> Input {
        if self.mode == Mode::Player { Input::Gestures } else { Input::Keys }
    }

    fn event(&mut self, ctx: &mut Context, event: Event, dirty: &mut Dirty) -> Nav {
        match (self.mode, event) {
            (Mode::Player, Event::Gesture(Gesture::Down(Key::Plus) | Gesture::Repeat(Key::Plus))) => self.change(ctx, true, dirty),
            (Mode::Player, Event::Gesture(Gesture::Down(Key::Minus) | Gesture::Repeat(Key::Minus))) => self.change(ctx, false, dirty),
            (Mode::Player, Event::Gesture(Gesture::Click(Key::Play | Key::Menu | Key::Back))) => return Nav::Close,
            (Mode::Limit, Event::Key(Key::Plus)) => self.show((self.ticks.level + 1).min(MAX_VOLUME), dirty),
            (Mode::Limit, Event::Key(Key::Minus)) => self.show(self.ticks.level.saturating_sub(1), dirty),
            (Mode::Limit, Event::Key(Key::Play | Key::Back)) => return Nav::Close,
            _ => {}
        }
        if self.mode == Mode::Player && clock::now_ms().wrapping_sub(self.last_key) >= TIMEOUT_MS {
            return Nav::Close;
        }
        Nav::Stay
    }
}

/// Ouvre l'écran. `first_step` : touche à appliquer tout de suite, plus ou moins.
pub fn run(ctx: &mut Context, first_step: Option<bool>) {
    let mut screen = VolumeScreen::new(ctx, Mode::Player, PLAYER_VOLUME, ctx.settings.volume);
    if let Some(plus_key) = first_step {
        screen.change(ctx, plus_key, &mut Dirty::new());
    }
    navigator::run(ctx, &mut screen);
    ctx.settings.save();
}

/// Réglage de la limite de volume. Lecture comme Retour gardent la valeur, et rien ne se
/// referme tout seul, comme sur le firmware d'origine.
pub fn run_limit(ctx: &mut Context, title: Text) {
    let limit = ctx.settings.volume_limit();
    let mut screen = VolumeScreen::new(ctx, Mode::Limit, title, limit);
    navigator::run(ctx, &mut screen);
    ctx.settings.set_volume_limit(screen.ticks.level);
    ctx.player.apply_volume(&ctx.settings);
    ctx.settings.save();
}
