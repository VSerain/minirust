//! Barre du haut : volume à gauche, titre au centre, batterie à droite.
use super::text;
use crate::resources::{Image, Pack};
use crate::engine::{battery, bluetooth};
use minirust_sdk::{mmc, usb};
use crate::ui::theme;
use minirust_sdk::display::{self, Rect, WIDTH};

const VOLUME_X: u16 = 23;
const DIGIT_WIDTH: u16 = 8;
const DIGIT_Y: u16 = 4;
const DIGIT_HEIGHT: u16 = 12;
const HEADPHONE_X: u16 = 49;
const HEADPHONE_Y: u16 = 3;
const BATTERY_X: u16 = 288;
const BATTERY_Y: u16 = 4;
const TITLE_X: u16 = 60;
const CARD_X: u16 = 269;
const BLUETOOTH_X: u16 = 245;
const BLUETOOTH_Y: u16 = 4;
const CARD_Y: u16 = 5;
const TITLE_WIDTH: u16 = 200;
const TITLE_Y: u16 = 2;

/// Où s'écrit le volume : trois chiffres au pas de `DIGIT_WIDTH`, le dernier dans toute sa
/// largeur (un pixel de plus que le pas).
pub fn volume_area(pack: &mut Pack) -> Rect {
    let (width, height) = pack.size(Image::Digit(0)).unwrap_or((DIGIT_WIDTH, DIGIT_HEIGHT));
    Rect::new(VOLUME_X, DIGIT_Y, 2 * DIGIT_WIDTH + width.max(DIGIT_WIDTH), height.max(DIGIT_HEIGHT))
}
/// La bande de la barre d'état, en haut de l'écran.
pub const BAR: Rect = Rect::new(0, 0, WIDTH, 20);

/// Redessine seulement le volume, pour ne pas toucher au reste de la barre.
pub fn draw_volume(pack: &mut Pack, volume: u8) {
    let v = volume as u32;
    for (i, digit) in [v / 100, v / 10 % 10, v % 10].into_iter().enumerate() {
        let x = VOLUME_X + i as u16 * DIGIT_WIDTH;
        if !pack.draw(Image::Digit(digit as u8), x, DIGIT_Y) {
            display::fill(x, DIGIT_Y, DIGIT_WIDTH, DIGIT_HEIGHT, theme::palette().panel);
            text::draw(x, TITLE_Y, &[b'0' as u16 + digit as u16], theme::palette().text, WIDTH);
        }
    }
}

/// Volume, casque si un morceau est ouvert, et batterie : ce qui ne change pas d'un
/// écran à l'autre.
pub fn draw_edges(pack: &mut Pack, volume: u8, playing: bool) {
    draw_volume(pack, volume);
    if playing {
        pack.draw(Image::Headphone, HEADPHONE_X, HEADPHONE_Y);
    }
    if bluetooth::is_on() {
        pack.draw(Image::BluetoothIcon, BLUETOOTH_X, BLUETOOTH_Y);
    }
    if mmc::card_present() {
        pack.draw(Image::CardIcon, CARD_X, CARD_Y);
    }
    draw_battery(pack);
}

/// Icône de batterie seule : elle change sans que l'écran soit redessiné.
pub fn draw_battery(pack: &mut Pack) {
    let level = battery::level();
    let image = if usb::cable() { Image::BatteryCharging(level) } else { Image::Battery(level) };
    pack.draw(image, BATTERY_X, BATTERY_Y);
}

pub fn draw(pack: &mut Pack, volume: u8, title: &[u16], playing: bool) {
    draw_edges(pack, volume, playing);
    text::draw_centered(TITLE_X, TITLE_WIDTH, TITLE_Y, title, theme::palette().accent);
}

/// Volume et lecture en cours, publiés par le navigateur à chaque tour : la barre d'état les
/// lit en se dessinant, comme la batterie, le Bluetooth et la carte. Gardés dans chaque
/// écran, ils restaient ceux de son ouverture : un volume réglé écran éteint ne se voyait pas
/// au rallumage.
static VOLUME: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);
static PLAYING: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

pub fn publish(volume: u8, playing: bool) {
    VOLUME.store(volume, core::sync::atomic::Ordering::Relaxed);
    PLAYING.store(playing, core::sync::atomic::Ordering::Relaxed);
}

fn published() -> (u8, bool) {
    (VOLUME.load(core::sync::atomic::Ordering::Relaxed), PLAYING.load(core::sync::atomic::Ordering::Relaxed))
}

/// La barre d'état complète, pour le moteur de rendu.
pub struct StatusBar {
    pub title: crate::resources::texts::Label,
}

impl crate::ui::render::Component for StatusBar {
    fn area(&self) -> Rect {
        BAR
    }

    fn draw(&self, pack: &mut Pack) {
        let (volume, playing) = published();
        draw(pack, volume, self.title.as_slice(), playing);
    }
}

/// Volume, casque, Bluetooth, carte et batterie, sans titre : les écrans de volume et de
/// lecture.
pub struct Edges;

impl crate::ui::render::Component for Edges {
    fn area(&self) -> Rect {
        BAR
    }

    fn draw(&self, pack: &mut Pack) {
        let (volume, playing) = published();
        draw_edges(pack, volume, playing);
    }
}
