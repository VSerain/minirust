//! Ce que la barre du haut montre en plus sur l'écran de lecture : filtre, mode de
//! répétition et égaliseur.
use crate::engine::playback::playlist::Mode;
use crate::engine::playback::player::Player;
use crate::engine::storage::settings::{Choice, Settings};
use crate::resources::{Image, Pack};

const FILTER_X: u16 = 136;
const FILTER_Y: u16 = 4;
const REPEAT_X: u16 = 218;
const REPEAT_Y: u16 = 2;
const SHUFFLE_Y: u16 = 4;
const EQ_X: u16 = 240;
const EQ_Y: u16 = 3;

/// Filtre, mode de lecture et égaliseur, dans la barre d'état de l'écran de lecture.
pub struct PlayerStatus {
    filter: u8,
    repeat: (Image, u16),
    equalizer: u8,
}

impl PlayerStatus {
    pub fn of(settings: &Settings, player: &Player) -> PlayerStatus {
        let repeat = match player.mode(settings) {
            Mode::RepeatAll => (Image::RepeatAllIcon, REPEAT_Y),
            Mode::RepeatOne => (Image::RepeatOneIcon, REPEAT_Y),
            Mode::Sequential => (Image::SequentialIcon, REPEAT_Y),
            Mode::Shuffle => (Image::ShuffleIcon, SHUFFLE_Y),
        };
        PlayerStatus { filter: settings.get(Choice::Filter) as u8, repeat, equalizer: settings.get(Choice::Equalizer) as u8 }
    }
}

impl crate::ui::render::Component for PlayerStatus {
    fn area(&self) -> minirust_sdk::display::Rect {
        minirust_sdk::display::Rect::new(FILTER_X, 0, crate::ui::components::status_bar::BAR.right() - FILTER_X, crate::ui::components::status_bar::BAR.height)
    }

    fn draw(&self, pack: &mut Pack) {
        pack.draw(Image::FilterName(self.filter), FILTER_X, FILTER_Y);
        pack.draw(self.repeat.0, REPEAT_X, self.repeat.1);
        pack.draw(Image::EqBadge(self.equalizer), EQ_X, EQ_Y);
    }
}
