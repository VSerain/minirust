//! Décodeurs audio.
//!
//! Ce crate ne connaît pas le matériel : il lit des octets et produit des
//! échantillons. Il tourne donc aussi sur PC, ce qui permet de le comparer à une
//! référence (voir `examples/flac2raw.rs`) avant de le mettre sur le lecteur.
#![cfg_attr(not(feature = "std"), no_std)]

pub mod flac;

/// D'où viennent les octets à décoder.
pub trait ByteSource {
    /// Octet suivant, ou `None` à la fin du fichier.
    fn next_byte(&mut self) -> Option<u8>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// Fin du fichier atteinte.
    End,
    /// Données incohérentes à cet endroit du fichier.
    Corrupt,
    /// Fichier valide, mais pas pris en charge.
    Unsupported,
}
