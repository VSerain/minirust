//! Dessin des images de l'interface (`drawings.rs`) à l'écran.
//!
//! Une image se peint ligne par ligne, seulement là où la découpe en cours le permet ;
//! les pixels qu'aucune forme ne couvre restent tels quels.
use super::drawings::{self, Drawing};
use super::Image;
use minirust_sdk::display::{self, Rect};

const WIDTH: usize = display::WIDTH as usize;

pub struct Pack;

impl Pack {
    pub fn open() -> Pack {
        Pack
    }

    /// Un seul thème : le choix du menu est sans effet.
    pub fn set_theme(&mut self, _theme: u32) {}

    /// Largeur et hauteur d'une image.
    pub fn size(&mut self, image: Image) -> Option<(u16, u16)> {
        let drawing = drawings::drawing(image);
        Some((drawing.width, drawing.height))
    }

    /// Dessine une image à sa place. Toujours disponible.
    pub fn draw(&mut self, image: Image, x: u16, y: u16) -> bool {
        let drawing = drawings::drawing(image);
        paint(&drawing, x, y, Rect::new(0, 0, drawing.width, drawing.height));
        true
    }

    /// Comme `draw` : les coins arrondis restent transparents.
    pub fn draw_keyed(&mut self, image: Image, x: u16, y: u16) -> bool {
        self.draw(image, x, y)
    }

    /// Les bobines sont fixes : rien ne change d'une image à la suivante.
    pub fn draw_reel_step(&mut self, _frame: u32, _frames: u32, _screen_y: u16) -> bool {
        true
    }

    /// Redessine une partie d'une image plein écran : c'est ainsi qu'on efface, puisque
    /// l'écran ne se relit pas.
    pub fn draw_part(&mut self, image: Image, x: u16, y: u16, width: u16, height: u16) -> bool {
        let drawing = drawings::drawing(image);
        paint(&drawing, 0, 0, Rect::new(x, y, width, height));
        true
    }
}

/// Peint la partie `part` (coordonnées de l'image) d'une image posée en (`x`, `y`).
fn paint(drawing: &Drawing, x: u16, y: u16, part: Rect) {
    let part = part.intersect(Rect::new(0, 0, drawing.width, drawing.height));
    let mut area = Rect::new(x + part.x, y + part.y, part.width, part.height).intersect(Rect::SCREEN);
    if let Some(clip) = display::clip() {
        area = area.intersect(clip);
    }
    if area.is_empty() {
        return;
    }
    let (left, width) = (area.x as i16 - x as i16, area.width as usize);
    let mut row = [0u16; WIDTH];
    let mut set = [false; WIDTH];
    let opaque = drawing.opaque();
    if opaque {
        display::window(area.x, area.y, area.width, area.height);
    }
    for screen_y in area.y..area.bottom() {
        set[..width].fill(false);
        drawing.paint_row(screen_y as i16 - y as i16, left, &mut row[..width], &mut set[..width]);
        if opaque {
            row[..width].iter().for_each(|&color| display::pixel(color));
            continue;
        }
        // Seuls les pixels couverts partent, par suites contiguës.
        let mut column = 0;
        while column < width {
            if !set[column] {
                column += 1;
                continue;
            }
            let run = set[column..width].iter().take_while(|&&on| on).count();
            display::window(area.x + column as u16, screen_y, run as u16, 1);
            row[column..column + run].iter().for_each(|&color| display::pixel(color));
            column += run;
        }
    }
}
