//! Animation des bobines de la cassette.
//!
//! Seul un pixel sur dix change d'une image à la suivante : après le premier dessin, on
//! n'envoie plus que ces différences. C'est l'animation la plus coûteuse du lecteur.
use crate::resources::ids::REEL_FRAMES;
use crate::resources::{Image, Pack};
use minirust_sdk::clock;

const Y: u16 = 55;
/// Temps entre deux images, relevé sur le firmware d'origine.
const FRAME_MS: u32 = 100;

pub struct Reels {
    frame: u8,
    next_at: u32,
}

impl Reels {
    pub fn new() -> Reels {
        Reels { frame: 0, next_at: 0 }
    }

    /// Dessine l'image entière, avec ce qui l'entoure.
    pub fn draw(&self, pack: &mut Pack) {
        pack.draw(Image::Reel(self.frame), 0, Y);
    }

    /// À appeler à chaque tour de boucle : passe à l'image suivante quand c'est l'heure.
    pub fn tick(&mut self, pack: &mut Pack) {
        let now = clock::now_ms();
        if now.wrapping_sub(self.next_at) as i32 >= 0 {
            self.next_at = now + FRAME_MS;
            let previous = self.frame;
            self.frame = (self.frame + 1) % REEL_FRAMES;
            if !pack.draw_reel_step(previous as u32, REEL_FRAMES as u32, Y) {
                self.draw(pack);
            }
        }
    }
}

/// Les bobines, pour le moteur de rendu : redessinées entières (au retour sur l'écran, à la
/// capture). Leur animation, elle, dessine directement ce qui change d'une image à l'autre
/// (`tick`) : rien ne se pose sur elles.
pub struct ReelsView {
    pub reels: Reels,
    pub size: (u16, u16),
}

impl crate::ui::render::Component for ReelsView {
    fn area(&self) -> minirust_sdk::display::Rect {
        minirust_sdk::display::Rect::new(0, Y, self.size.0, self.size.1)
    }

    fn draw(&self, pack: &mut Pack) {
        self.reels.draw(pack);
    }
}
