//! Ressources : images, police et textes.
//!
//! Cette couche isole l'interface de leur provenance : un écran demande
//! `Image::HomeFiles` ou `Text::Yes`, jamais un numéro ou une adresse. Pour remplacer
//! ce qui vient du firmware d'origine, seul ce dossier est à changer :
//!
//! - `ids.rs` : la liste des images et leur numéro dans le pack d'origine ;
//! - `rock.rs` : la lecture du format de pack d'origine ;
//! - `glyphs.rs` : la police d'origine, indexée par Unicode ;
//! - `font.rs` : une police de secours, générée par `tools/make_font.py` ;
//! - `texts.rs` : les textes de l'interface, dans chaque langue.
//!
//! Les fichiers eux-mêmes sont visibles dans `src/stock/`, voir son README. Si l'image
//! firmware ne les contient pas, le firmware démarre quand même sur la police de
//! secours, avec des aplats à la place des images.

pub mod console_font;
pub mod font;
pub mod glyphs;
pub mod ids;
mod rock;
pub mod texts;

pub use ids::Image;
pub use rock::Pack;
pub use texts::Text;
