//! Fond plein écran, avec un aplat si l'image n'est pas disponible.
use crate::resources::{Image, Pack};
use crate::ui::theme;
use echo_sdk::display;

pub fn draw(pack: &mut Pack, image: Image) {
    if !pack.draw(image, 0, 0) {
        display::clear(theme::palette().panel);
    }
}
