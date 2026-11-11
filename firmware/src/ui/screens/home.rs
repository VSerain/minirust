//! Accueil : cinq onglets, dans l'ordre du firmware d'origine.
use super::{clock, library, usb};
use crate::resources::{Image, Text};
use crate::ui::components::background;
use crate::ui::context::Context;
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

fn draw(ctx: &mut Context, tab: Tab) {
    background::draw(&mut ctx.pack, tab.image());
    let title = ctx.text(tab.title());
    ctx.draw_status(title.as_slice());
}

/// Affiche l'accueil sur l'onglet `start`, et renvoie celui choisi avec Lecture.
pub fn run(ctx: &mut Context, start: Tab) -> Tab {
    let mut index = TABS.iter().position(|t| *t == start).unwrap_or(0);
    draw(ctx, TABS[index]);
    loop {
        if ctx.library_check_due() {
            library::refresh_if_outdated(ctx);
            draw(ctx, TABS[index]);
        }
        if ctx.saver_due() {
            clock::run(ctx);
            draw(ctx, TABS[index]);
        }
        if ctx.usb_plugged() {
            usb::run(ctx);
            draw(ctx, TABS[index]);
        }
        // Retour maintenu sur l'accueil lui-même : rien à remonter, on va à l'onglet Musique.
        // Sans cela, `key` rendrait Retour sans fin et l'accueil tournerait à vide.
        if ctx.take_go_home() {
            index = TABS.iter().position(|t| *t == Tab::Music).unwrap_or(0);
            draw(ctx, TABS[index]);
            continue;
        }
        match ctx.key() {
            Some(Key::Minus) => index = (index + 1) % TABS.len(),
            Some(Key::Plus) => index = (index + TABS.len() - 1) % TABS.len(),
            Some(Key::Play) => return TABS[index],
            _ => continue,
        }
        draw(ctx, TABS[index]);
    }
}
