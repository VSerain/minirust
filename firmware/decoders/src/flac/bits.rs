//! Lecture bit à bit, en commençant par le bit de poids fort.
use crate::{ByteSource, Error};

const CACHE_BITS: u32 = 32;
const BYTE_BITS: u32 = 8;
/// Un seul `read` peut demander au plus cette taille : le cache se recharge par octet.
const MAX_SINGLE_READ: u32 = CACHE_BITS - BYTE_BITS + 1;

pub struct BitReader<S> {
    source: S,
    /// Bits en attente, le prochain à lire étant le bit de poids fort.
    cache: u32,
    count: u32,
}

impl<S: ByteSource> BitReader<S> {
    pub fn new(source: S) -> Self {
        BitReader { source, cache: 0, count: 0 }
    }

    fn refill(&mut self) {
        while self.count <= CACHE_BITS - BYTE_BITS {
            let Some(byte) = self.source.next_byte() else { return };
            self.cache |= (byte as u32) << (CACHE_BITS - BYTE_BITS - self.count);
            self.count += BYTE_BITS;
        }
    }

    fn consume(&mut self, n: u32) {
        // Un décalage de 32 n'est pas défini en Rust : il faut vider à la main.
        self.cache = if n == CACHE_BITS { 0 } else { self.cache << n };
        self.count -= n;
    }

    /// Lit `n` bits, de 0 à 32.
    #[inline]
    pub fn read(&mut self, n: u32) -> Result<u32, Error> {
        if n == 0 {
            return Ok(0);
        }
        if n >= MAX_SINGLE_READ {
            let high = self.read(n - 16)?;
            return Ok(high << 16 | self.read(16)?);
        }
        if self.count < n {
            self.refill();
            if self.count < n {
                return Err(Error::End);
            }
        }
        let value = self.cache >> (CACHE_BITS - n);
        self.consume(n);
        Ok(value)
    }

    /// Lit un entier signé de `n` bits, en complément à deux.
    #[inline]
    pub fn read_signed(&mut self, n: u32) -> Result<i32, Error> {
        if n == 0 {
            return Ok(0);
        }
        let value = self.read(n)?;
        let unused = CACHE_BITS - n;
        Ok(((value << unused) as i32) >> unused)
    }

    /// Compte les zéros jusqu'au prochain 1, qui est consommé aussi.
    #[inline]
    pub fn read_unary(&mut self) -> Result<u32, Error> {
        let mut zeros = 0;
        loop {
            if self.count == 0 {
                self.refill();
                if self.count == 0 {
                    return Err(Error::End);
                }
            }
            let run = self.cache.leading_zeros();
            if run < self.count {
                zeros += run;
                self.consume(run + 1);
                return Ok(zeros);
            }
            zeros += self.count;
            let all = self.count;
            self.consume(all);
        }
    }

    /// Lit un nombre codé en Rice avec le paramètre `k`, puis le remet en signé.
    #[inline]
    pub fn read_rice(&mut self, k: u32) -> Result<i32, Error> {
        let high = self.read_unary()?;
        let folded = high.wrapping_shl(k) | self.read(k)?;
        Ok((folded >> 1) as i32 ^ -((folded & 1) as i32))
    }

    pub fn source(&mut self) -> &mut S {
        &mut self.source
    }

    /// Oublie les bits en attente.
    pub fn discard(&mut self) {
        self.cache = 0;
        self.count = 0;
    }

    /// Octets entiers en attente dans le cache.
    pub fn buffered_bytes(&self) -> u32 {
        self.count / BYTE_BITS
    }

    /// Saute les bits restants de l'octet en cours.
    pub fn align(&mut self) {
        let extra = self.count % BYTE_BITS;
        self.consume(extra);
    }

    /// Saute `n` octets. La position doit être alignée.
    pub fn skip_bytes(&mut self, n: u32) -> Result<(), Error> {
        for _ in 0..n {
            self.read(BYTE_BITS)?;
        }
        Ok(())
    }
}
