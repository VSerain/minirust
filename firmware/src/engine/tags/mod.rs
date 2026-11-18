//! Tags d'un morceau : titre, artiste, album et genre, lus dans le fichier.
//!
//! Chaque format range ses tags à sa façon : `id3` (MP3, DSF, WAV), `vorbis` (FLAC,
//! OGG), `mp4` (AAC), `asf` (WMA), `riff` (WAV) et `ape`. Sans titre, le firmware
//! d'origine affiche le nom du fichier sans son extension : on fait de même.
mod ape;
mod asf;
mod id3;
mod mp4;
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
}

/// Les champs qu'on sait lire.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Title,
    Artist,
    Album,
    Genre,
}

impl Tags {
    pub const EMPTY: Tags = Tags { title: Label::EMPTY, artist: Label::EMPTY, album: Label::EMPTY, genre: Label::EMPTY };

    fn field(&mut self, field: Field) -> &mut Label {
        match field {
            Field::Title => &mut self.title,
            Field::Artist => &mut self.artist,
            Field::Album => &mut self.album,
            Field::Genre => &mut self.genre,
        }
    }

    /// Lit les tags d'un fichier. Le titre n'est jamais vide.
    pub fn read(entry: &Entry, volume: &mut Volume, format: Format) -> Tags {
        let mut tags = Tags::EMPTY;
        let mut reader = Reader::new(entry, volume);
        // Un fichier vide n'a rien à lire : sur le vrai lecteur, la médiathèque bouclait sans
        // fin sur l'un d'eux. Le titre vient alors du nom.
        let format = if entry.size == 0 { Format::Dff } else { format };
        match format {
            Format::Mp3 => id3::read_file(&mut reader, &mut tags),
            Format::Flac => vorbis::read_flac(&mut reader, &mut tags),
            Format::Ogg => vorbis::read_ogg(&mut reader, &mut tags),
            Format::Aac => mp4::read(&mut reader, &mut tags),
            Format::Wma => asf::read(&mut reader, &mut tags),
            Format::Wav => riff::read(&mut reader, &mut tags),
            Format::Ape => ape::read(&mut reader, &mut tags),
            Format::Dsf => id3::read_dsf(&mut reader, &mut tags),
            Format::Dff => {}
        }
        if tags.title.is_empty() {
            tags.title = name_without_extension(entry);
        }
        tags
    }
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
