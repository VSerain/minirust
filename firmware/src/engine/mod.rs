//! Fonctionnement interne du lecteur, sans aucun dessin et sans accès direct aux
//! registres : l'interface s'en sert, et lui-même s'appuie sur le SDK.
//!
//! - `storage` : FAT32, supports, dossiers et réglages ;
//! - `codecs` : décodeurs audio, et d'où ils viennent ;
//! - `playback` : lancer un morceau, volume, balance, morceau suivant ;
//! - `effects` : égaliseur ;
//! - `tags` : titre, artiste, album et genre des morceaux ;
//! - `cover` : pochette ; `lyrics` : paroles ;
//! - `library` : médiathèque.
pub mod battery;
pub mod bluetooth;
pub mod codecs;
pub mod cover;
pub mod effects;
pub mod events;
pub mod library;
pub mod lyrics;
pub mod playback;
pub mod exec;
pub mod sort;
pub mod storage;
pub mod tags;
pub mod time;
#[cfg_attr(not(feature = "etapes"), allow(dead_code))]
pub mod trace;
