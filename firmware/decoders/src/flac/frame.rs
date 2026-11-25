//! Trame FLAC : en-tête, sous-blocs, puis recombinaison des voies.
use super::bits::BitReader;
use super::{subframe, Frame, StreamInfo, MAX_CHANNELS};
use crate::{ByteSource, Error};

const SYNC_HIGH: u32 = 0xFF;
const SYNC_LOW: u32 = 0xF8;
const SYNC_LOW_MASK: u32 = 0xFC;
const CRC8_POLYNOMIAL: u8 = 0x07;

#[derive(Clone, Copy)]
enum Stereo {
    /// Chaque voie est codée telle quelle.
    Independent(usize),
    LeftSide,
    RightSide,
    MidSide,
}

/// Lit l'en-tête octet par octet en calculant son CRC.
struct Header<'a, S> {
    bits: &'a mut BitReader<S>,
    crc: u8,
}

impl<S: ByteSource> Header<'_, S> {
    fn add(&mut self, byte: u32) {
        self.crc ^= byte as u8;
        for _ in 0..8 {
            let top = self.crc & 0x80 != 0;
            self.crc <<= 1;
            if top {
                self.crc ^= CRC8_POLYNOMIAL;
            }
        }
    }

    fn byte(&mut self) -> Result<u32, Error> {
        let byte = self.bits.read(8)?;
        self.add(byte);
        Ok(byte)
    }

    fn word(&mut self) -> Result<u32, Error> {
        Ok(self.byte()? << 8 | self.byte()?)
    }

    /// Numéro de trame (ou du premier échantillon), codé comme de l'UTF-8 : le premier
    /// octet donne la longueur, chaque octet suivant apporte 6 bits.
    fn coded_number(&mut self) -> Result<u64, Error> {
        let first = self.byte()?;
        let extra = match (first as u8).leading_ones() {
            0 => 0,
            1 => return Err(Error::Corrupt),
            ones if ones <= 7 => ones - 1,
            _ => return Err(Error::Corrupt),
        };
        // Bits utiles du premier octet : ceux qui suivent le 0 de la marque de longueur.
        let mut value = (first & (0x7F >> extra)) as u64;
        for _ in 0..extra {
            let byte = self.byte()?;
            if byte & 0xC0 != 0x80 {
                return Err(Error::Corrupt);
            }
            value = value << 6 | (byte & 0x3F) as u64;
        }
        Ok(value)
    }
}

/// Avance jusqu'à la prochaine marque de début de trame, et renvoie son second octet.
fn find_sync<S: ByteSource>(bits: &mut BitReader<S>) -> Result<u32, Error> {
    bits.align();
    let mut previous = 0;
    loop {
        let byte = bits.read(8)?;
        if previous == SYNC_HIGH && byte & SYNC_LOW_MASK == SYNC_LOW {
            return Ok(byte);
        }
        previous = byte;
    }
}

fn block_size<S: ByteSource>(code: u32, header: &mut Header<S>) -> Result<usize, Error> {
    Ok(match code {
        0 => return Err(Error::Corrupt),
        1 => 192,
        2..=5 => 576 << (code - 2),
        6 => header.byte()? as usize + 1,
        7 => header.word()? as usize + 1,
        _ => 256 << (code - 8),
    })
}

fn skip_rate<S: ByteSource>(code: u32, header: &mut Header<S>) -> Result<(), Error> {
    match code {
        12 => {
            header.byte()?;
        }
        13 | 14 => {
            header.word()?;
        }
        15 => return Err(Error::Corrupt),
        _ => {}
    }
    Ok(())
}

fn sample_bits(code: u32, info: StreamInfo) -> Result<u32, Error> {
    match code {
        0 => Ok(info.bits),
        1 => Ok(8),
        2 => Ok(12),
        4 => Ok(16),
        5 => Ok(20),
        6 => Ok(24),
        _ => Err(Error::Corrupt),
    }
}

fn stereo_mode(code: u32) -> Result<Stereo, Error> {
    match code {
        0..=7 => Ok(Stereo::Independent(code as usize + 1)),
        8 => Ok(Stereo::LeftSide),
        9 => Ok(Stereo::RightSide),
        10 => Ok(Stereo::MidSide),
        _ => Err(Error::Corrupt),
    }
}

/// Retrouve la gauche et la droite à partir des voies codées.
fn recombine<const N: usize>(mode: Stereo, block: &mut [[i32; N]; MAX_CHANNELS], count: usize) {
    let (first, second) = block.split_at_mut(1);
    let pairs = first[0][..count].iter_mut().zip(second[0][..count].iter_mut());
    match mode {
        Stereo::Independent(_) => {}
        Stereo::LeftSide => pairs.for_each(|(left, side)| *side = left.wrapping_sub(*side)),
        Stereo::RightSide => pairs.for_each(|(side, right)| *side = side.wrapping_add(*right)),
        Stereo::MidSide => pairs.for_each(|(mid, side)| {
            let doubled = (*mid << 1) | (*side & 1);
            let (left, right) = (doubled.wrapping_add(*side) >> 1, doubled.wrapping_sub(*side) >> 1);
            *mid = left;
            *side = right;
        }),
    }
}

pub fn decode<S: ByteSource, const N: usize>(bits: &mut BitReader<S>, info: StreamInfo, block: &mut [[i32; N]; MAX_CHANNELS]) -> Result<Frame, Error> {
    let second = find_sync(bits)?;
    let mut header = Header { bits, crc: 0 };
    header.add(SYNC_HIGH);
    header.add(second);
    let sizes = header.byte()?;
    let format = header.byte()?;
    // Bit du bas de la marque : 0, trames de taille fixe, numérotées ; 1, taille variable,
    // repérées par leur premier échantillon.
    let number = header.coded_number()?;
    let count = block_size(sizes >> 4, &mut header)?;
    skip_rate(sizes & 0xF, &mut header)?;
    let expected = header.crc;
    if header.bits.read(8)? as u8 != expected {
        return Err(Error::Corrupt);
    }
    if count > N {
        return Err(Error::Unsupported);
    }
    let first = if second & 1 == 0 { number * info.block as u64 } else { number };
    let mode = stereo_mode(format >> 4)?;
    let depth = sample_bits(format >> 1 & 7, info)?;

    let channels = match mode {
        Stereo::Independent(n) => n,
        _ => 2,
    };
    if channels != info.channels as usize {
        return Err(Error::Corrupt);
    }
    for (channel, samples) in block.iter_mut().enumerate().take(channels) {
        // La voie de différence a un bit de plus que les autres.
        let side = match mode {
            Stereo::Independent(_) => false,
            Stereo::LeftSide | Stereo::MidSide => channel == 1,
            Stereo::RightSide => channel == 0,
        };
        subframe::decode(bits, &mut samples[..count], depth + side as u32)?;
    }
    recombine(mode, block, count);
    bits.align();
    bits.read(16)?; // CRC de la trame.
    Ok(Frame { count, first })
}
