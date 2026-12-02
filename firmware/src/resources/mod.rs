//! Ressources : images, polices et textes, tous propres à ce firmware.
//!
//! Cette couche isole l'interface de leur provenance : un écran demande
//! `Image::HomeFiles` ou `Text::Yes`, jamais un numéro ou une adresse.
//!
//! - `ids.rs` : la liste des images ;
//! - `drawings.rs` : leur dessin, fait par le code ;
//! - `pack.rs` : leur envoi à l'écran ;
//! - `glyphs.rs` : les polices, libres, indexées par Unicode (`firmware/fonts/`) ;
//! - `texts.rs` : les textes de l'interface, en français et en anglais.

pub mod console_font;
pub mod glyphs;
pub mod ids;
pub mod drawings;
mod pack;
pub mod texts;

pub use ids::Image;
pub use pack::Pack;
pub use texts::Text;
