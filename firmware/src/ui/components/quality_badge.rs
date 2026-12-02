//! Pastille de qualité : SQ pour le 16 bits sans perte, HR au-delà, DSD pour le DSD.
use crate::engine::codecs::format::Format;
use crate::engine::playback::stream::Stream;
use crate::resources::{Image, Pack};

const X: u16 = 252;
const Y: u16 = 118;
const COVER_X: u16 = 296;
const COVER_Y: u16 = 104;
const COVER_BLANK_X: u16 = 295;
const COVER_BLANK_Y: u16 = 103;
const CD_BITS: u32 = 16;

fn badge(stream: &Stream) -> Option<Image> {
    match stream.format() {
        Format::Dff | Format::Dsf => Some(Image::BadgeDsd),
        Format::Flac | Format::Wav | Format::Ape if stream.bits() > CD_BITS => Some(Image::BadgeHr),
        Format::Flac | Format::Wav | Format::Ape => Some(Image::BadgeSq),
        _ => None,
    }
}

/// Badge DSD, HR ou SQ, pour le moteur de rendu. `cover` : disposition avec pochette.
pub struct QualityBadge {
    badge: Option<Image>,
    cover: bool,
    size: (u16, u16),
}

impl QualityBadge {
    pub fn of(pack: &mut Pack, stream: &Stream, cover: bool) -> QualityBadge {
        let badge = badge(stream);
        let size = pack.size(badge.unwrap_or(Image::CoverBadgeBlank)).unwrap_or((0, 0));
        QualityBadge { badge, cover, size }
    }
}

impl crate::ui::render::Component for QualityBadge {
    fn area(&self) -> minirust_sdk::display::Rect {
        let (x, y) = match (self.badge, self.cover) {
            (Some(_), true) => (COVER_X, COVER_Y),
            (Some(_), false) => (X, Y),
            (None, true) => (COVER_BLANK_X, COVER_BLANK_Y),
            (None, false) => return minirust_sdk::display::Rect::default(),
        };
        minirust_sdk::display::Rect::new(x, y, self.size.0, self.size.1)
    }

    fn draw(&self, pack: &mut Pack) {
        draw_badge(pack, self.badge, self.cover);
    }
}

fn draw_badge(pack: &mut Pack, badge: Option<Image>, cover: bool) {
    match badge {
        Some(image) if cover => pack.draw(image, COVER_X, COVER_Y),
        Some(image) => pack.draw(image, X, Y),
        // Le fond avec pochette porte un dessin à cet endroit, à recouvrir sans badge.
        None if cover => pack.draw(Image::CoverBadgeBlank, COVER_BLANK_X, COVER_BLANK_Y),
        None => false,
    };
}
