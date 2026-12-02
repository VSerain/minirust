//! Pochette de l'écran de lecture. Elle recouvre le disque que porte le fond.
use crate::engine::cover::{picture, SIZE};
use crate::resources::{Image, Pack};
use minirust_sdk::display;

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

/// La pochette, une fois décodée (`size`), pour le moteur de rendu.
pub struct CoverArt {
    pub size: Option<(usize, usize)>,
    /// Taille de l'image qui efface le disque : une ligne de plus que le carré.
    pub blank: (u16, u16),
}

impl crate::ui::render::Component for CoverArt {
    fn area(&self) -> display::Rect {
        if self.size.is_none() {
            return display::Rect::default();
        }
        display::Rect::new(X, Y, BOX, BOX).union(display::Rect::new(X, Y, self.blank.0, self.blank.1))
    }

    fn draw(&self, pack: &mut Pack) {
        if let Some((width, height)) = self.size {
            draw(pack, width, height);
        }
    }
}
