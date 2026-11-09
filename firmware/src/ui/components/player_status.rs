//! Ce que la barre du haut montre en plus sur l'écran de lecture : filtre, mode de
//! répétition et égaliseur.
use crate::engine::playback::playlist::{self, Mode};
use crate::engine::storage::settings::{Choice, Settings};
use crate::resources::{Image, Pack};

const FILTER_X: u16 = 136;
const FILTER_Y: u16 = 4;
const REPEAT_X: u16 = 218;
const REPEAT_Y: u16 = 2;
const SHUFFLE_Y: u16 = 4;
const EQ_X: u16 = 240;
const EQ_Y: u16 = 3;

pub fn draw(pack: &mut Pack, settings: &Settings) {
    pack.draw(Image::FilterName(settings.get(Choice::Filter) as u8), FILTER_X, FILTER_Y);
    let (image, y) = match playlist::mode(settings) {
        Mode::RepeatAll => (Image::RepeatAllIcon, REPEAT_Y),
        Mode::RepeatOne => (Image::RepeatOneIcon, REPEAT_Y),
        Mode::Sequential => (Image::SequentialIcon, REPEAT_Y),
        Mode::Shuffle => (Image::ShuffleIcon, SHUFFLE_Y),
    };
    pack.draw(image, REPEAT_X, y);
    pack.draw(Image::EqBadge(settings.get(Choice::Equalizer) as u8), EQ_X, EQ_Y);
}
