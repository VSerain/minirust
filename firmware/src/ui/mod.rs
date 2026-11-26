//! Interface.
//!
//! - `theme` : couleurs et dimensions communes ;
//! - `components` : un fichier par élément visuel, sans logique d'application ;
//! - `screens` : un fichier par écran, qui assemble des composants et réagit aux touches ;
//! - `context` : ce que tous les écrans partagent ;
//! - `gestures` : clic, double clic et appui long ;
//! - `console` : commandes reçues sur le port série USB (version `etapes`) ;
//! - `debug_overlay` : charge des cœurs et pile en haut de l'écran (version `etapes`).
pub mod components;
#[cfg(feature = "etapes")]
pub mod console;
pub mod context;
#[cfg(feature = "etapes")]
pub mod debug_overlay;
pub mod controls;
pub mod gestures;
pub mod navigator;
pub mod render;
pub mod screens;
pub mod theme;
