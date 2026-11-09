//! Médiathèque : la liste de tous les morceaux, classés par nom, artiste, album et genre.
//!
//! - `database` : le fichier de la base, dans une zone réservée de la mémoire interne ;
//! - `scan` : parcourt les supports et remplit la base ;
//! - `m3u` : les listes de lecture.
pub mod database;
pub mod m3u;
pub mod scan;
