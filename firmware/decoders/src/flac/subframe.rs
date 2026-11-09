//! Sous-bloc : les échantillons d'une voie.
//!
//! Sauf cas simples, un sous-bloc donne quelques échantillons bruts, puis une
//! formule qui prédit chaque échantillon à partir des précédents. Seul l'écart à
//! cette prédiction (le « résidu ») est stocké, ce qui prend très peu de place.
use super::bits::BitReader;
use crate::{ByteSource, Error};

const KIND_CONSTANT: u32 = 0;
const KIND_VERBATIM: u32 = 1;
const KIND_FIXED_FIRST: u32 = 8;
const KIND_FIXED_LAST: u32 = 12;
const KIND_LPC_FIRST: u32 = 32;
const MAX_LPC_ORDER: usize = 32;
const INVALID_PRECISION: u32 = 0xF;

pub fn decode<S: ByteSource>(bits: &mut BitReader<S>, out: &mut [i32], depth: u32) -> Result<(), Error> {
    if bits.read(1)? != 0 {
        return Err(Error::Corrupt);
    }
    let kind = bits.read(6)?;
    // Des bits toujours nuls en bas des échantillons sont retirés à l'encodage.
    let wasted = if bits.read(1)? != 0 { bits.read_unary()? + 1 } else { 0 };
    if wasted >= depth {
        return Err(Error::Corrupt);
    }
    let depth = depth - wasted;
    match kind {
        KIND_CONSTANT => out.fill(bits.read_signed(depth)?),
        KIND_VERBATIM => read_warm_up(bits, out, depth)?,
        KIND_FIXED_FIRST..=KIND_FIXED_LAST => fixed(bits, out, depth, (kind - KIND_FIXED_FIRST) as usize)?,
        KIND_LPC_FIRST.. => lpc(bits, out, depth, (kind - KIND_LPC_FIRST) as usize + 1)?,
        _ => return Err(Error::Corrupt),
    }
    if wasted != 0 {
        out.iter_mut().for_each(|s| *s <<= wasted);
    }
    Ok(())
}

fn read_warm_up<S: ByteSource>(bits: &mut BitReader<S>, out: &mut [i32], depth: u32) -> Result<(), Error> {
    for sample in out {
        *sample = bits.read_signed(depth)?;
    }
    Ok(())
}

/// Lit les résidus, placés après les `order` premiers échantillons.
fn residual<S: ByteSource>(bits: &mut BitReader<S>, out: &mut [i32], order: usize) -> Result<(), Error> {
    let (parameter_bits, escape) = match bits.read(2)? {
        0 => (4, 0xF),
        1 => (5, 0x1F),
        _ => return Err(Error::Corrupt),
    };
    let partition_order = bits.read(4)?;
    let partitions = 1usize << partition_order;
    let per_partition = out.len() >> partition_order;
    if per_partition << partition_order != out.len() || per_partition < order {
        return Err(Error::Corrupt);
    }
    let mut at = order;
    for partition in 0..partitions {
        let end = (partition + 1) * per_partition;
        let parameter = bits.read(parameter_bits)?;
        if parameter == escape {
            let raw_bits = bits.read(5)?;
            for sample in &mut out[at..end] {
                *sample = bits.read_signed(raw_bits)?;
            }
        } else {
            for sample in &mut out[at..end] {
                *sample = bits.read_rice(parameter)?;
            }
        }
        at = end;
    }
    Ok(())
}

/// Prédicteurs fixes : polynômes d'ordre 0 à 4.
fn fixed<S: ByteSource>(bits: &mut BitReader<S>, out: &mut [i32], depth: u32, order: usize) -> Result<(), Error> {
    if order > out.len() {
        return Err(Error::Corrupt);
    }
    read_warm_up(bits, &mut out[..order], depth)?;
    residual(bits, out, order)?;
    for i in order..out.len() {
        let predicted = match order {
            0 => 0,
            1 => out[i - 1],
            2 => 2 * out[i - 1] - out[i - 2],
            3 => 3 * out[i - 1] - 3 * out[i - 2] + out[i - 3],
            _ => 4 * out[i - 1] - 6 * out[i - 2] + 4 * out[i - 3] - out[i - 4],
        };
        out[i] = out[i].wrapping_add(predicted);
    }
    Ok(())
}

/// Prédiction linéaire : somme pondérée des échantillons précédents.
fn lpc<S: ByteSource>(bits: &mut BitReader<S>, out: &mut [i32], depth: u32, order: usize) -> Result<(), Error> {
    if order > out.len() {
        return Err(Error::Corrupt);
    }
    read_warm_up(bits, &mut out[..order], depth)?;
    let precision = bits.read(4)?;
    if precision == INVALID_PRECISION {
        return Err(Error::Corrupt);
    }
    let precision = precision + 1;
    let shift = bits.read_signed(5)?;
    if shift < 0 {
        return Err(Error::Corrupt);
    }
    let mut coefficients = [0i32; MAX_LPC_ORDER];
    for c in &mut coefficients[..order] {
        *c = bits.read_signed(precision)?;
    }
    residual(bits, out, order)?;

    let coefficients = &coefficients[..order];
    // Sur 32 bits le calcul est bien plus rapide, si la somme ne peut pas déborder.
    let sum_bits = depth + precision + usize::BITS - order.leading_zeros();
    for i in order..out.len() {
        let (history, rest) = out.split_at_mut(i);
        let recent = history[i - order..].iter().rev();
        let predicted = if sum_bits <= 32 {
            coefficients.iter().zip(recent).fold(0i32, |sum, (c, s)| sum.wrapping_add(c.wrapping_mul(*s))) >> shift
        } else {
            (coefficients.iter().zip(recent).fold(0i64, |sum, (c, s)| sum + *c as i64 * *s as i64) >> shift) as i32
        };
        rest[0] = rest[0].wrapping_add(predicted);
    }
    Ok(())
}
