//! Décodeur FLAC, écrit d'après la spécification RFC 9639.
//!
//! Un fichier FLAC commence par `fLaC` et des blocs de métadonnées, puis enchaîne
//! des trames. Une trame contient un sous-bloc (« subframe ») par voie, et chaque
//! sous-bloc décrit ses échantillons par une prédiction et une petite correction.
//!
//! Limites : deux voies, 24 bits et `MAX_BLOCK` échantillons par trame au plus.
//! Le CRC de fin de trame n'est pas vérifié : seul celui de l'en-tête l'est.
mod bits;
mod frame;
mod subframe;

use crate::{ByteSource, Error};
use bits::BitReader;

/// Nombre maximal d'échantillons par voie dans une trame. Les blocs plus petits
/// (`next_block` est générique) gardent la place pour les fichiers courants : 4608 au plus
/// dans le sous-ensemble « streamable » de la spécification, jusqu'à 48 kHz.
pub const MAX_BLOCK: usize = 8192;
pub const SUBSET_MAX_BLOCK: usize = 4608;
pub const MAX_CHANNELS: usize = 2;
const MAX_BITS: u32 = 24;
const MAGIC: u32 = 0x664C_6143;
const ID3_MAGIC: u32 = 0x4944_3303;
const ID3_MAGIC_MASK: u32 = 0xFFFF_FF00;
const BLOCK_STREAMINFO: u32 = 0;

/// Échantillons d'une trame, une ligne par voie.
pub type Block = [[i32; MAX_BLOCK]; MAX_CHANNELS];

/// Une trame décodée : son nombre d'échantillons par voie, et la place du premier dans le
/// morceau (en échantillons par voie).
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub count: usize,
    pub first: u64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StreamInfo {
    pub hertz: u32,
    pub channels: u32,
    /// Taille de bloc annoncée (la plus petite) : sert à placer les trames numérotées.
    pub block: u32,
    pub bits: u32,
    /// Nombre d'échantillons par voie, 0 s'il n'est pas connu.
    pub total_frames: u64,
}

pub struct Decoder<S> {
    bits: BitReader<S>,
    info: StreamInfo,
}

/// Une étiquette ID3 peut précéder le fichier : sa taille s'écrit sur 7 bits par octet.
fn skip_id3<S: ByteSource>(bits: &mut BitReader<S>) -> Result<u32, Error> {
    bits.read(16)?; // Fin de version, puis drapeaux.
    let mut size = 0;
    for _ in 0..4 {
        size = size << 7 | bits.read(8)? & 0x7F;
    }
    bits.skip_bytes(size)?;
    bits.read(32)
}

fn read_stream_info<S: ByteSource>(bits: &mut BitReader<S>) -> Result<StreamInfo, Error> {
    let block = bits.read(16)?;
    bits.read(16)?; // Taille de bloc maximale.
    bits.read(24)?; // Taille de trame minimale.
    bits.read(24)?; // Taille de trame maximale.
    let hertz = bits.read(20)?;
    let channels = bits.read(3)? + 1;
    let sample_bits = bits.read(5)? + 1;
    let high = bits.read(4)? as u64;
    let total_frames = high << 32 | bits.read(32)? as u64;
    bits.skip_bytes(16)?; // Empreinte MD5.
    Ok(StreamInfo { hertz, channels, block, bits: sample_bits, total_frames })
}

impl<S: ByteSource> Decoder<S> {
    /// Lit l'en-tête du fichier, jusqu'à la première trame.
    pub fn open(source: S) -> Result<Self, Error> {
        let mut bits = BitReader::new(source);
        let mut magic = bits.read(32)?;
        if magic & ID3_MAGIC_MASK == ID3_MAGIC & ID3_MAGIC_MASK {
            magic = skip_id3(&mut bits)?;
        }
        if magic != MAGIC {
            return Err(Error::Unsupported);
        }
        let mut info = None;
        loop {
            let last = bits.read(1)? != 0;
            let kind = bits.read(7)?;
            let size = bits.read(24)?;
            if kind == BLOCK_STREAMINFO {
                info = Some(read_stream_info(&mut bits)?);
            } else {
                bits.skip_bytes(size)?;
            }
            if last {
                break;
            }
        }
        let info = info.ok_or(Error::Corrupt)?;
        if info.channels as usize > MAX_CHANNELS || info.bits > MAX_BITS {
            return Err(Error::Unsupported);
        }
        Ok(Decoder { bits, info })
    }

    pub fn info(&self) -> StreamInfo {
        self.info
    }

    /// La source, pour la déplacer (saut dans le morceau) : appeler `discard` ensuite.
    pub fn source(&mut self) -> &mut S {
        self.bits.source()
    }

    /// Oublie les bits lus d'avance : la prochaine lecture repart de la source, qui vient
    /// d'être déplacée. La trame suivante est cherchée par sa marque de début.
    pub fn discard(&mut self) {
        self.bits.discard();
    }

    /// Octets lus d'avance par le décodeur, pas encore consommés.
    pub fn buffered_bytes(&self) -> u32 {
        self.bits.buffered_bytes()
    }

    /// Décode la trame suivante. Une trame abîmée est sautée ; une trame plus longue que
    /// `block` rend `Err(Unsupported)`. `Err(End)` marque la fin du fichier.
    pub fn next_block<const N: usize>(&mut self, block: &mut [[i32; N]; MAX_CHANNELS]) -> Result<Frame, Error> {
        loop {
            match frame::decode(&mut self.bits, self.info, block) {
                Err(Error::Corrupt) => continue,
                other => return other,
            }
        }
    }
}
