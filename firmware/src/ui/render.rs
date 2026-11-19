//! Moteur de rendu, étape 3 de `docs/MOTEURS.md`.
//!
//! Un écran est fait de composants posés les uns sur les autres (`Component`), du fond vers
//! le dessus. Un composant ne dessine jamais de lui-même quand son état change : il signale
//! la zone à refaire (`Dirty::add`), et le moteur la redessine (`render`) en demandant à
//! chaque composant qui la touche de se dessiner, sous une découpe qui ne laisse passer que
//! cette zone (`display::set_clip`). Le fond se redessine ainsi par morceaux, sans tampon
//! d'image : l'écran garde lui-même son image.
//!
//! En version `etapes`, la même mécanique sert la capture d'écran (`capture`) : l'écran est
//! redessiné bande par bande dans un tampon au lieu de la dalle, et part sur le port série.
use crate::resources::Pack;
use echo_sdk::display::{self, Rect};

/// Un élément d'écran.
pub trait Component {
    /// Où il se dessine.
    fn area(&self) -> Rect;
    /// Se dessine en entier : le moteur se charge de ne laisser passer que la zone à refaire.
    fn draw(&self, pack: &mut Pack);
}

/// Zones à redessiner au plus : au-delà, ou si elles se touchent, elles fusionnent.
const MAX_DIRTY: usize = 8;

/// Zones de l'écran à redessiner au prochain `render`.
pub struct Dirty {
    rects: [Rect; MAX_DIRTY],
    len: usize,
}

impl Dirty {
    pub const fn new() -> Dirty {
        Dirty { rects: [Rect::new(0, 0, 0, 0); MAX_DIRTY], len: 0 }
    }

    /// Tout l'écran.
    pub fn all() -> Dirty {
        let mut dirty = Dirty::new();
        dirty.add(Rect::SCREEN);
        dirty
    }

    pub fn add(&mut self, rect: Rect) {
        let mut rect = rect.intersect(Rect::SCREEN);
        if rect.is_empty() {
            return;
        }
        // Une zone qui en touche une autre l'absorbe, et peut alors en toucher d'autres.
        let mut i = 0;
        while i < self.len {
            if self.rects[i].touches(rect) {
                rect = rect.union(self.rects[i]);
                self.len -= 1;
                self.rects[i] = self.rects[self.len];
                i = 0;
            } else {
                i += 1;
            }
        }
        if self.len == MAX_DIRTY {
            self.rects[0] = self.rects[..self.len].iter().fold(rect, |all, r| all.union(*r));
            self.len = 1;
            return;
        }
        self.rects[self.len] = rect;
        self.len += 1;
    }
}

/// Ce qu'on rend : des composants, visités du fond vers le dessus.
pub trait Layers {
    fn layers(&self, visit: &mut dyn FnMut(&dyn Component));
}

/// Dessine, dans `area`, les composants qui la touchent, du fond vers le dessus.
fn draw_area(screen: &dyn Layers, area: Rect, pack: &mut Pack) {
    screen.layers(&mut |layer| {
        if layer.area().touches(area) {
            layer.draw(pack);
        }
    });
}

/// Redessine tout, tout de suite : sous une fenêtre de dialogue, l'écran est redessiné
/// assombri avant que la fenêtre se pose dessus.
pub fn render_all(screen: &dyn Layers, pack: &mut Pack) {
    draw_area(screen, Rect::SCREEN, pack);
}

/// Redessine les zones sales, puis les oublie.
pub fn render(screen: &dyn Layers, dirty: &mut Dirty, pack: &mut Pack) {
    for rect in &dirty.rects[..dirty.len] {
        display::set_clip(Some(*rect));
        draw_area(screen, *rect, pack);
    }
    display::set_clip(None);
    dirty.len = 0;
}

#[cfg(feature = "etapes")]
pub use capture::capture;

#[cfg(feature = "etapes")]
mod capture {
    use super::{draw_area, Layers};
    use crate::resources::Pack;
    use echo_sdk::display::{self, Rect, HEIGHT, WIDTH};
    use echo_sdk::{clock, usb};

    /// Lignes par bande : 10 Ko de tampon.
    const BAND_ROWS: usize = 16;
    static mut BAND: [u16; WIDTH as usize * BAND_ROWS] = [0; WIDTH as usize * BAND_ROWS];
    /// Le port série USB garde 4 Ko à envoyer : on lui donne la bande par morceaux.
    const CHUNK: usize = 512;
    const ROOM_WANTED: usize = 4096 - CHUNK;
    const GIVE_UP_MS: u32 = 2000;

    /// Envoie l'écran sur le port série : une ligne `= capture LARGEUR HAUTEUR`, puis les
    /// pixels RGB565 en petit-boutiste, ligne par ligne (`tools/capture.py` en fait une image).
    pub fn capture(screen: &dyn Layers, pack: &mut Pack) {
        usb::write(b"= capture 320 170\r\n");
        let band = unsafe { &mut *core::ptr::addr_of_mut!(BAND) };
        let mut top = 0;
        while top < HEIGHT {
            let rows = (HEIGHT - top).min(BAND_ROWS as u16);
            let band = &mut band[..rows as usize * WIDTH as usize];
            band.fill(0);
            display::capture_into(band, top);
            draw_area(screen, Rect::new(0, top, WIDTH, rows), pack);
            display::end_capture();
            let bytes = unsafe { core::slice::from_raw_parts(band.as_ptr() as *const u8, band.len() * 2) };
            for chunk in bytes.chunks(CHUNK) {
                // Un PC qui ne lit plus ne doit pas figer le lecteur.
                let started = clock::now_ms();
                while usb::pending() > ROOM_WANTED {
                    if clock::now_ms().wrapping_sub(started) > GIVE_UP_MS {
                        return;
                    }
                    usb::poll();
                }
                usb::write(chunk);
                usb::poll();
            }
            top += rows;
        }
    }
}
