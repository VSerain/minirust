//! L'affichage, sans rien mesurer : une police intégrée, des lignes de texte, et la page
//! du rapport.
//!
//! - `font` : police 5×7, pour ne dépendre d'aucune ressource du stockage ;
//! - `line` : composer une ligne de texte et de nombres ;
//! - `report` : la mise en page des résultats.
pub mod font;
pub mod line;
pub mod report;
