//! Égaliseur personnalisé : cinq bandes, de 100 Hz à 10 kHz, réglables de -10 à +10 dB.
//!
//! Comme sur le firmware d'origine : Plus et Moins règlent la bande choisie, d'1 dB par
//! appui et en continu si on garde la touche ; Menu passe à la bande suivante et revient à
//! la première après la dernière. Lecture enregistre, Retour abandonne les changements.
//! Le son suit chaque pas, comme pour les préréglages.
use crate::engine::effects::custom_eq_tables::MAX_DB;
use crate::engine::effects::equalizer::CUSTOM;
use crate::engine::storage::settings::EQ_BANDS;
use crate::resources::{Image, Text};
use crate::ui::components::background::Backdrop;
use crate::ui::components::eq_sliders::Band;
use crate::ui::components::status_bar::StatusBar;
use crate::ui::context::Context;
use crate::ui::gestures::Gesture;
use crate::ui::navigator::{self, Event, Nav, Screen};
use crate::ui::render::{Component, Dirty, Layers};
use echo_sdk::keys::Key;

/// Titre de l'écran : « Personnalisé ».
const TITLE: Text = Text(254);

struct EqScreen {
    backdrop: Backdrop,
    status: StatusBar,
    bands: [Band; EQ_BANDS],
    selected: usize,
    saved: bool,
}

impl EqScreen {
    fn values(&self) -> [i8; EQ_BANDS] {
        core::array::from_fn(|i| self.bands[i].db)
    }
}

impl Layers for EqScreen {
    fn layers(&self, visit: &mut dyn FnMut(&dyn Component)) {
        visit(&self.backdrop);
        for band in &self.bands {
            visit(band);
        }
        visit(&self.status);
    }
}

impl Screen for EqScreen {
    fn event(&mut self, ctx: &mut Context, event: Event, dirty: &mut Dirty) -> Nav {
        let Event::Gesture(gesture) = event else { return Nav::Stay };
        let selected = self.selected;
        let before = self.bands[selected].db;
        // Garder Plus ou Moins enfoncé répète le pas, à la cadence des gestes : l'origine
        // parcourt toute la glissière en moins de trois secondes.
        let after = match gesture {
            Gesture::Down(Key::Plus) | Gesture::Repeat(Key::Plus) => (before + 1).min(MAX_DB),
            Gesture::Down(Key::Minus) | Gesture::Repeat(Key::Minus) => (before - 1).max(-MAX_DB),
            Gesture::Down(Key::Menu) => {
                self.bands[selected].chosen = false;
                self.selected = (selected + 1) % EQ_BANDS;
                self.bands[self.selected].chosen = true;
                dirty.add(self.bands[selected].area());
                dirty.add(self.bands[self.selected].area());
                return Nav::Stay;
            }
            // Un clic, pas un appui long : l'origine ignore OK gardé enfoncé.
            Gesture::Click(Key::Play) => {
                ctx.settings.custom_eq = self.values();
                ctx.settings.save();
                self.saved = true;
                return Nav::Close;
            }
            // Le menu remet alors le réglage enregistré dans les oreilles. L'origine, elle,
            // garde l'aperçu jusqu'au morceau suivant, alors que l'écran l'a oublié.
            Gesture::Click(Key::Back) => return Nav::Close,
            _ => return Nav::Stay,
        };
        if after != before {
            self.bands[selected].db = after;
            dirty.add(self.bands[selected].area());
            ctx.player.preview_equalizer(CUSTOM, &self.values(), &ctx.settings);
        }
        Nav::Stay
    }
}

/// Ouvre l'écran. Rend vrai si les réglages ont été enregistrés.
pub fn run(ctx: &mut Context) -> bool {
    let values = ctx.settings.custom_eq;
    let column = ctx.pack.size(Image::EqColumn(false)).unwrap_or((0, 0));
    let knob = ctx.pack.size(Image::EqKnob(false)).unwrap_or((0, 0));
    // Chaque ouverture repart de la première bande.
    let mut screen = EqScreen {
        backdrop: Backdrop(Image::EqBackground),
        status: StatusBar { volume: ctx.settings.volume, title: ctx.text(TITLE), playing: ctx.player.is_active() },
        bands: core::array::from_fn(|index| Band { index, db: values[index], chosen: index == 0, column, knob }),
        selected: 0,
        saved: false,
    };
    // Le OK qui a ouvert l'écran est encore enfoncé : son relâchement ne doit pas valider.
    ctx.absorb_keys();
    navigator::run(ctx, &mut screen);
    screen.saved
}
