//! Décodeurs audio.
//!
//! Cette couche isole la lecture de la provenance des décodeurs, comme `resources`
//! le fait pour les images. Pour l'instant ils viennent du firmware d'origine :
//!
//! - `format.rs` : reconnaître un fichier ;
//! - `modules.rs` : charger un décodeur d'origine dans le cœur 1 ;
//! - `stock.rs` : dialoguer avec lui ;
//! - `ours.rs` et `core1_api.rs` : notre programme du cœur 1 (`firmware/core1`) et notre
//!   échange avec lui, qui remplace peu à peu les décodeurs d'origine ;
//! - `mp4.rs` : repérer l'ALAC (format retiré) parmi les `.m4a`, sinon de l'AAC.
//!
//! Pour remplacer un décodeur par le tien (`firmware/decoders/` contient déjà FLAC),
//! il suffit d'offrir les mêmes fonctions que `stock::StockCodec`.
pub mod core1_api;
pub mod format;
pub mod modules;
mod mp4;
pub mod ours;
pub mod stock;
