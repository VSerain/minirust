//! Décode un FLAC en PCM brut 32 bits, sur PC, pour comparer à une référence.
//! usage : cargo run --target x86_64-unknown-linux-gnu --features std --example flac2raw IN OUT
use minirust_decoders::flac::{Block, Decoder, MAX_BLOCK};
use minirust_decoders::{ByteSource, Error};
use std::io::Write;

struct Bytes(std::vec::IntoIter<u8>);

impl ByteSource for Bytes {
    fn next_byte(&mut self) -> Option<u8> {
        self.0.next()
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let input = std::fs::read(&args[1]).unwrap();
    let mut decoder = Decoder::open(Bytes(input.into_iter())).unwrap();
    let info = decoder.info();
    eprintln!("{info:?}");
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[2]).unwrap());
    let mut block: Box<Block> = Box::new([[0; MAX_BLOCK]; 2]);
    let shift = 32 - info.bits;
    let mut frames = 0u64;
    loop {
        match decoder.next_block(&mut block) {
            Ok(frame) => {
                let count = frame.count;
                frames += count as u64;
                for i in 0..count {
                    for c in 0..info.channels as usize {
                        out.write_all(&(block[c][i] << shift).to_le_bytes()).unwrap();
                    }
                }
            }
            Err(Error::End) => break,
            Err(e) => panic!("{e:?}"),
        }
    }
    eprintln!("{frames} trames");
}
