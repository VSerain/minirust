//! Texte qui défile quand il ne tient pas dans sa zone.
//!
//! Comme sur le firmware d'origine, il avance d'un caractère à la fois, et seuls des
//! caractères entiers sont affichés. Le fond est repris de l'image plein écran, puisque
//! l'écran ne se relit pas.
use super::text;
use crate::resources::glyphs::Font;
use crate::resources::texts::Label;
use crate::resources::{Image, Pack};
use echo_sdk::display;

/// Temps entre deux pas, relevé sur le firmware d'origine.
pub const STEP_MS: u32 = 500;
const HEIGHT: u16 = 16;

/// Comment effacer la zone.
#[derive(Clone, Copy)]
pub enum Background {
    Color(u16),
    Image(Image),
}

#[derive(Clone, Copy)]
pub struct Zone {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub color: u16,
    pub font: Font,
    /// Centrer le texte, ou le coller à gauche.
    pub centered: bool,
    pub background: Background,
}

pub struct Marquee {
    zone: Zone,
    text: Label,
    /// Premier caractère affiché.
    first: usize,
}

impl Marquee {
    pub fn new(zone: Zone, text: Label) -> Marquee {
        Marquee { zone, text, first: 0 }
    }

    fn visible(&self) -> &[u16] {
        &self.text.as_slice()[self.first..]
    }

    /// Largeur des caractères qui tiennent entiers dans la zone.
    fn fitting_width(&self) -> u16 {
        let mut used = 0;
        for c in self.visible() {
            let width = text::width_in(self.zone.font, &[*c]);
            if used + width > self.zone.width {
                break;
            }
            used += width;
        }
        used
    }

    pub fn draw(&self, pack: &mut Pack) {
        let zone = &self.zone;
        match zone.background {
            Background::Color(color) => display::fill(zone.x, zone.y, zone.width, HEIGHT, color),
            Background::Image(image) => {
                pack.draw_part(image, zone.x, zone.y, zone.width, HEIGHT);
            }
        }
        // Arrondi vers la droite, comme le firmware d'origine.
        let x = if zone.centered { zone.x + (zone.width - self.fitting_width() + 1) / 2 } else { zone.x };
        text::draw_in(zone.font, x, zone.y, self.visible(), zone.color, zone.x + zone.width);
    }

    /// Avance d'un pas sans dessiner. Vrai si le texte a bougé (sa zone est à redessiner).
    pub fn advance(&mut self) -> bool {
        let font = self.zone.font;
        if text::width_in(font, self.text.as_slice()) <= self.zone.width {
            return false;
        }
        let at_end = text::width_in(font, self.visible()) <= self.zone.width;
        self.first = if at_end { 0 } else { self.first + 1 };
        true
    }

    /// Avance d'un pas, s'il y a de quoi.
    pub fn step(&mut self, pack: &mut Pack) {
        if self.advance() {
            self.draw(pack);
        }
    }
}

impl crate::ui::render::Component for Marquee {
    fn area(&self) -> display::Rect {
        display::Rect::new(self.zone.x, self.zone.y, self.zone.width, HEIGHT)
    }

    fn draw(&self, pack: &mut Pack) {
        Marquee::draw(self, pack);
    }
}

/// Le nom de la ligne choisie, qui défile s'il est trop long. Il ne se dessine qu'à partir de
/// son premier pas : avant, la ligne garde sa barre de sélection d'origine sous le texte.
pub struct Scrolling {
    marquee: Marquee,
    started: bool,
    next_step: u32,
}

impl Scrolling {
    pub fn new(zone: Zone, text: Label) -> Scrolling {
        Scrolling { marquee: Marquee::new(zone, text), started: false, next_step: echo_sdk::clock::now_ms() + STEP_MS }
    }

    /// À chaque passage : avance d'un pas quand c'est l'heure, et signale sa zone.
    pub fn tick(&mut self, dirty: &mut crate::ui::render::Dirty) {
        let now = echo_sdk::clock::now_ms();
        if now.wrapping_sub(self.next_step) as i32 >= 0 {
            self.next_step = now + STEP_MS;
            if self.marquee.advance() {
                self.started = true;
                dirty.add(crate::ui::render::Component::area(&self.marquee));
            }
        }
    }
}

impl crate::ui::render::Component for Scrolling {
    fn area(&self) -> display::Rect {
        if self.started { crate::ui::render::Component::area(&self.marquee) } else { display::Rect::default() }
    }

    fn draw(&self, pack: &mut Pack) {
        self.marquee.draw(pack);
    }
}
