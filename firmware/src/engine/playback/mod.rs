//! Lecture audio, sans aucun dessin : l'écran du lecteur s'en sert pour jouer.
//!
//! Une source (`wav_source`, ou un décodeur de `codecs`) remplit l'anneau, et `feeder` le
//! vide vers la sortie audio sous interruption, pour que le son ne dépende pas de l'écran.
//! `stream` relie les deux, et note dans `health` les coupures et la réserve d'avance.
//! `output` applique volume, balance, filtre et gain ; `playlist` décide du morceau suivant, et `player` tient le tout ensemble : il
//! continue de jouer quel que soit l'écran affiché.
mod feeder;
pub mod health;
pub mod output;
pub mod player;
pub mod playlist;
pub mod ring;
pub mod sink;
pub mod stream;
mod wav;
mod wav_source;
