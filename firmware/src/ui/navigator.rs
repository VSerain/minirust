//! Navigateur, étape 4 de `docs/MOTEURS.md` : la boucle commune des écrans portés sur le moteur
//! de rendu.
//!
//! Un écran (`Screen`) ne boucle plus lui-même : il donne ses composants et réagit aux
//! événements ; `run` rend ce qui a changé, sert la capture d'écran (version `etapes`), lit
//! les gestes et les lui transmet, jusqu'à ce qu'il demande à fermer. Écran éteint, rien ne
//! se dessine. Les écrans pas encore
//! portés appellent `run` comme ils appelaient l'ancien `run` de l'écran : les deux mondes
//! cohabitent jusqu'à ce que tout soit porté.
use crate::engine::events::{self, Notice};
use crate::ui::components::status_bar;
use crate::ui::context::Context;
use crate::ui::gestures::Gesture;
use crate::ui::render::{render, Dirty, Layers};
use minirust_sdk::keys::Key;

/// Ce qui arrive à un écran.
#[derive(Clone, Copy)]
pub enum Event {
    /// Un geste (écrans qui lisent les gestes : appui, répétition, double clic…).
    Gesture(Gesture),
    /// Une touche relâchée, comme dans les listes (écrans qui lisent les touches).
    Key(Key),
    /// Un passage de la boucle sans rien de nouveau : pour les écrans qui suivent l'heure.
    Idle,
    /// Un événement du moteur (morceau changé, pochette prête…).
    Notice(Notice),
}

/// Ce que l'écran demande après un événement.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Stay,
    Close,
}

/// Comment l'écran lit les touches.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Gestures,
    Keys,
}

pub trait Screen: Layers {
    fn input(&self) -> Input {
        Input::Gestures
    }
    /// Met l'état à jour, marque dans `dirty` ce qui est à redessiner.
    fn event(&mut self, ctx: &mut Context, event: Event, dirty: &mut Dirty) -> Nav;
}

/// Un écran vu comme ce qu'on rend (le compilateur ne convertit pas `dyn Screen` en
/// `dyn Layers` de lui-même).
struct View<'a>(&'a dyn Screen);

impl Layers for View<'_> {
    fn layers(&self, visit: &mut dyn FnMut(&dyn crate::ui::render::Component)) {
        self.0.layers(visit);
    }
}

/// Montre `screen` jusqu'à ce qu'il demande à fermer.
pub fn run(ctx: &mut Context, screen: &mut dyn Screen) {
    let outer = ctx.set_renderable(true);
    let mut dirty = Dirty::all();
    let mut was_on = ctx.screen_on();
    loop {
        // Écran éteint, aucun écran ne dessine : les zones à refaire s'accumulent, et au
        // rallumage tout est redessiné d'un coup (ce qui a changé entre-temps compris).
        let on = ctx.screen_on();
        if on && !was_on {
            dirty = Dirty::all();
        }
        was_on = on;
        status_bar::publish(ctx.settings.volume, ctx.player.is_active());
        #[cfg(feature = "etapes")]
        if crate::ui::debug_overlay::take_erase() {
            dirty.add(status_bar::BAR);
        }
        if on {
            #[cfg(feature = "etapes")]
            let covered = !dirty.is_empty();
            render(&View(screen), &mut dirty, &mut ctx.pack);
            #[cfg(feature = "etapes")]
            crate::ui::debug_overlay::draw(covered);
        }
        #[cfg(feature = "etapes")]
        if ctx.take_capture_request() {
            crate::ui::render::capture(&View(screen), &mut ctx.pack);
        }
        let event = match screen.input() {
            Input::Gestures => ctx.gesture().map_or(Event::Idle, Event::Gesture),
            Input::Keys => ctx.key().map_or(Event::Idle, Event::Key),
        };
        if screen.event(ctx, event, &mut dirty) == Nav::Close {
            break;
        }
        // Les événements du moteur arrivés pendant ce tour.
        let mut close = false;
        while let Some(notice) = events::take() {
            if screen.event(ctx, Event::Notice(notice), &mut dirty) == Nav::Close {
                close = true;
                break;
            }
        }
        if close {
            break;
        }
    }
    ctx.set_renderable(outer);
}
