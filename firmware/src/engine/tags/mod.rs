//! Tags d'un morceau : titre, artiste, album, genre, numéros de piste et de disque.
//!
//! Chaque format range ses tags à sa façon : `id3` (MP3, WAV), `vorbis` (FLAC) et
//! `riff` (WAV). Sans titre, le firmware
//! d'origine affiche le nom du fichier sans son extension : on fait de même.
mod id3;
pub mod reader;
mod riff;
mod text;
mod vorbis;

use crate::engine::codecs::format::Format;
use crate::engine::storage::fat::{Entry, Volume};
use crate::resources::texts::Label;
use reader::Reader;

#[derive(Clone, Copy)]
pub struct Tags {
    pub title: Label,
    pub artist: Label,
    pub album: Label,
    pub genre: Label,
    /// Place dans l'album : disque × 1000 + piste, 0 si inconnue. Rangé par lui dans un album.
    pub number: u16,
    /// Textes des numéros, comme « 3/12 », avant `number`.
    track: Label,
    disc: Label,
}

/// Les champs qu'on sait lire.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Title,
    Artist,
    Album,
    Genre,
    Track,
    Disc,
}

impl Tags {
    pub const EMPTY: Tags = Tags { title: Label::EMPTY, artist: Label::EMPTY, album: Label::EMPTY, genre: Label::EMPTY, number: 0, track: Label::EMPTY, disc: Label::EMPTY };

    fn field(&mut self, field: Field) -> &mut Label {
        match field {
            Field::Title => &mut self.title,
            Field::Artist => &mut self.artist,
            Field::Album => &mut self.album,
            Field::Genre => &mut self.genre,
            Field::Track => &mut self.track,
            Field::Disc => &mut self.disc,
        }
    }

    /// Lit les tags d'un fichier. Le titre n'est jamais vide.
    pub fn read(entry: &Entry, volume: &mut Volume, format: Format) -> Tags {
        let mut tags = Tags::EMPTY;
        let mut reader = Reader::new(entry, volume);
        // Un fichier vide n'a rien à lire : sur le vrai lecteur, la médiathèque bouclait sans
        // fin sur l'un d'eux. Le titre vient alors du nom.
        match format {
            _ if entry.size == 0 => {}
            Format::Mp3 => id3::read_file(&mut reader, &mut tags),
            Format::Flac => vorbis::read_flac(&mut reader, &mut tags),
            Format::Wav => riff::read(&mut reader, &mut tags),
        }
        if tags.title.is_empty() {
            tags.title = name_without_extension(entry);
        }
        tags.number = (leading_number(&tags.disc).min(MAX_DISC) * 1000 + leading_number(&tags.track).min(999)) as u16;
        tags
    }
}

const MAX_DISC: u32 = 60;

/// Le nombre au début d'un texte : 3 pour « 3/12 », 0 sans chiffre.
fn leading_number(text: &Label) -> u32 {
    let digits = text.as_slice().iter().skip_while(|c| **c == b' ' as u16).take_while(|c| (b'0' as u16..=b'9' as u16).contains(*c));
    digits.fold(0u32, |n, c| n.saturating_mul(10).saturating_add((*c - b'0' as u16) as u32))
}

fn name_without_extension(entry: &Entry) -> Label {
    let name = entry.name();
    let dot = name.iter().rposition(|c| *c == b'.' as u16).unwrap_or(name.len());
    let mut label = Label::EMPTY;
    for c in &name[..dot] {
        label.push(*c);
    }
    label
}
