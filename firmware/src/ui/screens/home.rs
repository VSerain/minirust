//! Accueil : cinq onglets, dans l'ordre du firmware d'origine. Porté sur le moteur de rendu.
use super::{clock, library, usb};
use crate::resources::texts::Label;
use crate::resources::{Image, Text};
use crate::ui::components::background::Backdrop;
use crate::ui::components::status_bar::StatusBar;
use crate::ui::context::Context;
use crate::ui::navigator::{self, Event, Input, Nav, Screen};
use crate::ui::render::{Component, Dirty, Layers};
use echo_sdk::display::Rect;
use echo_sdk::keys::Key;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Files,
    Library,
    Music,
    MusicSettings,
    System,
}

const TABS: [Tab; 5] = [Tab::Files, Tab::Library, Tab::Music, Tab::MusicSettings, Tab::System];

impl Tab {
    fn image(self) -> Image {
        match self {
            Tab::Files => Image::HomeFiles,
            Tab::Library => Image::HomeLibrary,
            Tab::Music => Image::HomeMusic,
            Tab::MusicSettings => Image::HomeMusicSettings,
            Tab::System => Image::HomeSystem,
        }
    }

    pub fn title(self) -> Text {
        match self {
            Tab::Files => Text::BROWSE_FILES,
            Tab::Library => Text::LIBRARY,
            Tab::Music => Text::MUSIC_PLAYBACK,
            Tab::MusicSettings => Text::MUSIC_SETTINGS,
            Tab::System => Text::SYSTEM_SETTINGS,
        }
    }
}

struct HomeScreen {
    index: usize,
    backdrop: Backdrop,
    status: StatusBar,
    chosen: Option<Tab>,
}

impl HomeScreen {
    /// L'onglet `index`, tout à redessiner (volume et lecture ont pu changer ailleurs).
    fn show(&mut self, ctx: &mut Context, index: usize, dirty: &mut Dirty) {
        let tab = TABS[index];
        self.index = index;
        self.backdrop = Backdrop(tab.image());
        self.status = StatusBar { volume: ctx.settings.volume, title: ctx.text(tab.title()), playing: ctx.player.is_active() };
        dirty.add(Rect::SCREEN);
    }
}

impl Layers for HomeScreen {
    fn layers(&self, visit: &mut dyn FnMut(&dyn Component)) {
        visit(&self.backdrop);
        visit(&self.status);
    }
}

impl Screen for HomeScreen {
    fn input(&self) -> Input {
        Input::Keys
    }

    fn event(&mut self, ctx: &mut Context, event: Event, dirty: &mut Dirty) -> Nav {
        let index = self.index;
        if ctx.library_check_due() {
            library::refresh_if_outdated(ctx);
            self.show(ctx, index, dirty);
        }
        if ctx.saver_due() {
            clock::run(ctx);
            self.show(ctx, index, dirty);
        }
        if ctx.usb_plugged() {
            usb::run(ctx);
            self.show(ctx, index, dirty);
        }
        // Retour maintenu sur l'accueil lui-même : rien à remonter, on va à l'onglet Musique.
        // Sans cela, `key` rendrait Retour sans fin et l'accueil tournerait à vide.
        if ctx.take_go_home() {
            let music = TABS.iter().position(|t| *t == Tab::Music).unwrap_or(0);
            self.show(ctx, music, dirty);
            return Nav::Stay;
        }
        match event {
            Event::Key(Key::Minus) => self.show(ctx, (index + 1) % TABS.len(), dirty),
            Event::Key(Key::Plus) => self.show(ctx, (index + TABS.len() - 1) % TABS.len(), dirty),
            Event::Key(Key::Play) => {
                self.chosen = Some(TABS[index]);
                return Nav::Close;
            }
            _ => {}
        }
        Nav::Stay
    }
}

/// Affiche l'accueil sur l'onglet `start`, et renvoie celui choisi avec Lecture.
pub fn run(ctx: &mut Context, start: Tab) -> Tab {
    let index = TABS.iter().position(|t| *t == start).unwrap_or(0);
    let mut screen = HomeScreen { index, backdrop: Backdrop(start.image()), status: StatusBar { volume: 0, title: Label::EMPTY, playing: false }, chosen: None };
    screen.show(ctx, index, &mut Dirty::new());
    navigator::run(ctx, &mut screen);
    screen.chosen.unwrap_or(start)
}
