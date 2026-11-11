//! Décodeurs audio.
//!
//! Cette couche isole la lecture de la provenance des décodeurs, comme `resources`
//! le fait pour les images. Pour l'instant ils viennent du firmware d'origine :
//!
//! - `format.rs` : reconnaître un fichier ;
//! - `modules.rs` : charger un décodeur d'origine dans le cœur 1 ;
//! - `stock.rs` : dialoguer avec lui ;
//! - `mp4.rs` : repérer l'ALAC (format retiré) parmi les `.m4a`, sinon de l'AAC.
//!
//! Pour remplacer un décodeur par le tien (`firmware/decoders/` contient déjà FLAC),
//! il suffit d'offrir les mêmes fonctions que `stock::StockCodec`.
pub mod format;
mod modules;
mod mp4;
pub mod stock;
