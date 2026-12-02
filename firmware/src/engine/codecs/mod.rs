//! Décodeurs audio.
//!
//! MP3, FLAC et WAV sont décodés par notre programme du cœur 1 (`firmware/core1`) :
//!
//! - `format.rs` : reconnaître un fichier ;
//! - `modules.rs` : charger le programme dans le cœur 1 ;
//! - `ours.rs` et `core1_api.rs` : notre échange avec lui.
//!
//! Un nouveau format s'ajoute dans `firmware/core1`, puis dans `format.rs`.
pub mod core1_api;
pub mod format;
pub mod modules;
pub mod ours;
