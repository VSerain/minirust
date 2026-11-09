//! Effets appliqués au son, entre le décodeur et la sortie.
//!
//! Le filtre numérique et le gain sont faits par les DAC (voir `playback::output`) :
//! seul l'égaliseur passe par le logiciel.
pub mod equalizer;
mod eq_tables;
pub mod custom_eq_tables;
