//! Fond plein écran, avec un aplat si l'image n'est pas disponible.
use crate::resources::{Image, Pack};
use crate::ui::theme;
use minirust_sdk::display;

pub fn draw(pack: &mut Pack, image: Image) {
    if !pack.draw(image, 0, 0) {
        display::clear(theme::palette().panel);
    }
}

/// Un fond plein écran, pour le moteur de rendu.
pub struct Backdrop(pub Image);

impl crate::ui::render::Component for Backdrop {
    fn area(&self) -> display::Rect {
        display::Rect::SCREEN
    }

    fn draw(&self, pack: &mut Pack) {
        draw(pack, self.0);
    }
}
