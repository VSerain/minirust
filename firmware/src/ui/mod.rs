//! Interface.
//!
//! - `theme` : couleurs et dimensions communes ;
//! - `components` : un fichier par élément visuel, sans logique d'application ;
//! - `screens` : un fichier par écran, qui assemble des composants et réagit aux touches ;
//! - `context` : ce que tous les écrans partagent ;
//! - `gestures` : clic, double clic et appui long.
pub mod components;
pub mod context;
pub mod gestures;
pub mod screens;
pub mod theme;
