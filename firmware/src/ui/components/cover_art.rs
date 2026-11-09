//! Pochette de l'écran de lecture. Elle recouvre le disque que porte le fond.
use crate::engine::cover::{picture, SIZE};
use crate::resources::{Image, Pack};
use echo_sdk::display;

const X: u16 = 17;
const Y: u16 = 22;
const BOX: u16 = SIZE as u16;

/// La pochette réduite, centrée dans son carré. Une image du pack efface le disque.
pub fn draw(pack: &mut Pack, width: usize, height: usize) {
    pack.draw(Image::CoverBlank, X, Y);
    let (left, top) = (X + (BOX - width as u16) / 2, Y + (BOX - height as u16) / 2);
    display::window(left, top, width as u16, height as u16);
    for row in 0..height {
        for pixel in &picture()[row * SIZE..row * SIZE + width] {
            display::pixel(*pixel);
        }
    }
}
