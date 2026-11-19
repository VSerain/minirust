//! Interface.
//!
//! - `theme` : couleurs et dimensions communes ;
//! - `components` : un fichier par élément visuel, sans logique d'application ;
//! - `screens` : un fichier par écran, qui assemble des composants et réagit aux touches ;
//! - `context` : ce que tous les écrans partagent ;
//! - `gestures` : clic, double clic et appui long ;
//! - `console` : commandes reçues sur le port série USB (version `etapes`).
pub mod components;
#[cfg(feature = "etapes")]
pub mod console;
pub mod context;
pub mod controls;
pub mod gestures;
pub mod navigator;
pub mod render;
pub mod screens;
pub mod theme;
