//! Décodeur JPEG, pour les pochettes.
//!
//! Le JPEG « baseline » est accepté en 4:2:0, 4:2:2, 4:4:4 et en gris. C'est plus que le
//! firmware d'origine, qui s'arrête au 4:2:0 : presque toutes les pochettes de la
//! bibliothèque sont en 4:4:4. Le JPEG progressif demanderait de garder toute l'image
//! en mémoire : il renvoie `None`, et l'écran garde son disque.
//!
//! Une image se décode par rangées de blocs, une à chaque appel de `step` : une
//! grande pochette prend du temps, et la musique doit continuer. On ne garde que les
//! pixels de l'image réduite, au fil de l'eau.
use super::{picture, Place, SIZE};
use crate::engine::storage::fat::{Entry, Volume};
use crate::engine::storage::file::File;
use minirust_sdk::mmc::SECTOR;

const CURSOR: usize = 0;
/// Lu d'une seule commande quand les secteurs se suivent : un secteur à la fois, une
/// pochette de quelques centaines de Ko prenait des secondes sur le vrai lecteur, et le son
/// coupait pendant ce temps.
const BUFFER_BYTES: usize = 16 * SECTOR;
const BLOCK: usize = 64;
const BLOCK_SIZE: usize = 8;
/// Au plus deux blocs d'une composante sur chaque axe.
const MAX_BLOCKS: usize = 4;
const COMPONENTS: usize = 3;
/// Valeur neutre de la couleur, pour une image en gris.
const NEUTRAL: u8 = 128;
const TABLES: usize = 4;
const MAX_CODE_BITS: usize = 16;

const SOF_BASELINE: u8 = 0xC0;
const DHT: u8 = 0xC4;
const RST_FIRST: u8 = 0xD0;
const RST_LAST: u8 = 0xD7;
const SOI: u8 = 0xD8;
const EOI: u8 = 0xD9;
const SOS: u8 = 0xDA;
const DQT: u8 = 0xDB;
const DRI: u8 = 0xDD;

/// Ordre de lecture des coefficients d'un bloc.
const ZIGZAG: [u8; BLOCK] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56,
    57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

#[derive(Clone, Copy)]
struct Huffman {
    /// Plus grand code de chaque longueur, ou -1. Premier symbole de chaque longueur.
    max_code: [i32; MAX_CODE_BITS + 1],
    first_code: [i32; MAX_CODE_BITS + 1],
    first_symbol: [u16; MAX_CODE_BITS + 1],
    symbols: [u8; 256],
}

const NO_HUFFMAN: Huffman =
    Huffman { max_code: [-1; MAX_CODE_BITS + 1], first_code: [0; MAX_CODE_BITS + 1], first_symbol: [0; MAX_CODE_BITS + 1], symbols: [0; 256] };

#[derive(Clone, Copy, Default)]
struct Component {
    quant: usize,
    dc_table: usize,
    ac_table: usize,
    dc: i32,
    /// Blocs de cette composante dans un groupe, sur chaque axe.
    across: usize,
    down: usize,
}

pub struct Decoder {
    file: File,
    end: u32,
    /// Version `etapes` : pas faits, temps passé dedans (ms), tours sautés faute de réserve de
    /// son, et départ du décodage.
    steps: u32,
    working_ms: u32,
    skipped: u32,
    started_ms: u32,
    at: usize,
    filled: usize,
    bits: u32,
    bit_count: u32,
    /// Marqueur rencontré dans les données : on rend des zéros jusqu'à ce qu'on s'en occupe.
    marker: Option<u8>,
    quant: [[u16; BLOCK]; TABLES],
    dc: [Huffman; TABLES],
    ac: [Huffman; TABLES],
    components: [Component; COMPONENTS],
    restart_interval: u32,
    restart_left: u32,
    width: usize,
    height: usize,
    out_width: usize,
    out_height: usize,
    /// Nombre de composantes : 3, ou 1 pour une image en gris.
    component_count: usize,
    /// Taille d'un groupe de blocs, en blocs : le plus grand échantillonnage sur chaque axe.
    max_across: usize,
    max_down: usize,
    mcus_across: usize,
    mcu_row: usize,
    /// Prochaine ligne de l'image réduite à remplir.
    out_row: usize,
    /// Dans la rangée en cours : prochain groupe de blocs, et prochaine colonne réduite.
    across: usize,
    out_column: usize,
    /// Côté des blocs calculés : 8, ou 4, 2, 1 pour une image bien plus grande que la sortie.
    reduced: usize,
}

/// Transformée inverse sur huit valeurs, en virgule fixe sur 12 bits.
#[inline]
fn idct_1d(v: [i32; 8]) -> ([i32; 4], [i32; 4]) {
    const F0_541: i32 = 2217;
    const F1_847: i32 = 7567;
    const F0_765: i32 = 3135;
    const F1_175: i32 = 4816;
    const F0_298: i32 = 1223;
    const F2_053: i32 = 8410;
    const F3_072: i32 = 12586;
    const F1_501: i32 = 6149;
    const F0_899: i32 = 3685;
    const F2_562: i32 = 10497;
    const F1_961: i32 = 8034;
    const F0_390: i32 = 1597;
    let z = (v[2] + v[6]) * F0_541;
    let (even2, even3) = (z - v[6] * F1_847, z + v[2] * F0_765);
    let (even0, even1) = ((v[0] + v[4]) << 12, (v[0] - v[4]) << 12);
    let (t0, t1, t2, t3) = (v[7], v[5], v[3], v[1]);
    let (z1, z2, z3, z4) = (t0 + t3, t1 + t2, t0 + t2, t1 + t3);
    let z5 = (z3 + z4) * F1_175;
    let (z3, z4) = (z5 - z3 * F1_961, z5 - z4 * F0_390);
    let (z1, z2) = (-z1 * F0_899, -z2 * F2_562);
    let odd = [t3 * F1_501 + z1 + z4, t2 * F3_072 + z2 + z3, t1 * F2_053 + z2 + z4, t0 * F0_298 + z1 + z3];
    ([even0 + even3, even1 + even2, even1 - even2, even0 - even3], odd)
}

/// Remplace un bloc de coefficients par ses 64 pixels.
fn idct(block: &[i32; BLOCK], out: &mut [u8; BLOCK]) {
    const PASS1_SHIFT: i32 = 10;
    const PASS2_SHIFT: i32 = 17;
    const ROUND1: i32 = 1 << (PASS1_SHIFT - 1);
    const ROUND2: i32 = (1 << (PASS2_SHIFT - 1)) + (128 << PASS2_SHIFT);
    let mut work = [0i32; BLOCK];
    for x in 0..8 {
        let column = core::array::from_fn(|y| block[y * 8 + x]);
        let (even, odd) = idct_1d(column);
        for i in 0..4 {
            work[i * 8 + x] = (even[i] + odd[i] + ROUND1) >> PASS1_SHIFT;
            work[(7 - i) * 8 + x] = (even[i] - odd[i] + ROUND1) >> PASS1_SHIFT;
        }
    }
    for y in 0..8 {
        let row = core::array::from_fn(|x| work[y * 8 + x]);
        let (even, odd) = idct_1d(row);
        for i in 0..4 {
            out[y * 8 + i] = ((even[i] + odd[i] + ROUND2) >> PASS2_SHIFT).clamp(0, 255) as u8;
            out[y * 8 + 7 - i] = ((even[i] - odd[i] + ROUND2) >> PASS2_SHIFT).clamp(0, 255) as u8;
        }
    }
}

/// `C(u) cos((2x+1)uπ/2n)` sur 12 bits, pour une transformée inverse réduite à n × n.
const REDUCED_2: [[i32; 2]; 2] = [[2896, 2896], [2896, -2896]];
const REDUCED_4: [[i32; 4]; 4] = [[2896, 3784, 2896, 1567], [2896, 1567, -2896, -3784], [2896, -1567, -2896, 3784], [2896, -3784, 2896, -1567]];
const REDUCED_SHIFT: u32 = 12;

/// Transformée inverse réduite : `n` × `n` pixels (1, 2 ou 4, rangés à la suite) à partir
/// des seules fréquences basses. Chaque pixel vaut la moyenne des (8/n)² pixels qu'il
/// remplace : pour une grande pochette réduite à 125 pixels, inutile de les calculer tous.
fn idct_reduced(block: &[i32; BLOCK], n: usize, out: &mut [u8; BLOCK]) {
    let table = |x: usize, u: usize| -> i32 {
        match n {
            1 => 2896,
            2 => REDUCED_2[x][u],
            _ => REDUCED_4[x][u],
        }
    };
    let mut rows = [[0i32; 4]; 4];
    for v in 0..n {
        for x in 0..n {
            // En 64 bits : un coefficient continu fois sa quantification dépasse 2^19.
            let sum: i64 = (0..n).map(|u| table(x, u) as i64 * block[v * 8 + u] as i64).sum();
            rows[v][x] = ((sum + (1 << (REDUCED_SHIFT - 1))) >> REDUCED_SHIFT) as i32;
        }
    }
    // Facteur 1/4 de la transformée JPEG, et le décalage de 128.
    const SHIFT: u32 = REDUCED_SHIFT + 2;
    for y in 0..n {
        for x in 0..n {
            let sum: i64 = (0..n).map(|v| table(y, v) as i64 * rows[v][x] as i64).sum();
            out[y * n + x] = (((sum + (1 << (SHIFT - 1))) >> SHIFT) + 128).clamp(0, 255) as u8;
        }
    }
}

fn to_rgb565(y: i32, cb: i32, cr: i32) -> u16 {
    let (cb, cr) = (cb - 128, cr - 128);
    let r = (y + ((cr * 91881 + 32768) >> 16)).clamp(0, 255) as u16;
    let g = (y - ((cb * 22554 + cr * 46802 + 32768) >> 16)).clamp(0, 255) as u16;
    let b = (y + ((cb * 116130 + 32768) >> 16)).clamp(0, 255) as u16;
    (r >> 3) << 11 | (g >> 2) << 5 | b >> 3
}

impl Decoder {
    /// Lit les en-têtes de l'image. `None` si elle n'est pas d'un genre accepté.
    pub fn open(entry: &Entry, place: Place, volume: &mut Volume) -> Option<&'static mut Decoder> {
        let decoder = decoder();
        decoder.file = File::new(entry);
        decoder.file.seek(CURSOR, place.offset);
        decoder.end = place.offset + place.length;
        (decoder.steps, decoder.working_ms, decoder.skipped, decoder.started_ms) = (0, 0, 0, minirust_sdk::clock::now_ms());
        (decoder.at, decoder.filled, decoder.bits, decoder.bit_count, decoder.marker) = (0, 0, 0, 0, None);
        (decoder.restart_interval, decoder.mcu_row, decoder.out_row, decoder.width) = (0, 0, 0, 0);
        (decoder.across, decoder.out_column) = (0, 0);
        decoder.read_headers(volume)?;
        Some(decoder)
    }

    fn byte(&mut self, volume: &mut Volume) -> Option<u8> {
        if self.at == self.filled {
            let left = self.end.saturating_sub(self.file.position(CURSOR)) as usize;
            let wanted = left.min(BUFFER_BYTES);
            self.filled = if wanted == 0 { 0 } else { self.file.read(CURSOR, volume, buffer().as_mut_ptr(), wanted) };
            self.at = 0;
            if self.filled == 0 {
                return None;
            }
        }
        self.at += 1;
        Some(buffer()[self.at - 1])
    }

    fn word(&mut self, volume: &mut Volume) -> Option<usize> {
        Some((self.byte(volume)? as usize) << 8 | self.byte(volume)? as usize)
    }

    fn skip(&mut self, volume: &mut Volume, count: usize) -> Option<()> {
        for _ in 0..count {
            self.byte(volume)?;
        }
        Some(())
    }

    fn read_headers(&mut self, volume: &mut Volume) -> Option<()> {
        if self.byte(volume)? != 0xFF || self.byte(volume)? != SOI {
            return None;
        }
        loop {
            while self.byte(volume)? != 0xFF {}
            let mut marker = self.byte(volume)?;
            while marker == 0xFF {
                marker = self.byte(volume)?;
            }
            let length = self.word(volume)?.checked_sub(2)?;
            match marker {
                SOF_BASELINE => self.read_frame(volume)?,
                DQT => self.read_quant(volume, length)?,
                DHT => self.read_huffman(volume, length)?,
                DRI => self.restart_interval = self.word(volume)? as u32,
                SOS => return self.read_scan(volume),
                // Progressif, arithmétique, sans perte : refusés.
                0xC1..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return None,
                _ => self.skip(volume, length)?,
            }
        }
    }

    fn read_frame(&mut self, volume: &mut Volume) -> Option<()> {
        let precision = self.byte(volume)?;
        self.height = self.word(volume)?;
        self.width = self.word(volume)?;
        let count = self.byte(volume)? as usize;
        if precision != 8 || (count != COMPONENTS && count != 1) || self.width == 0 || self.height == 0 {
            return None;
        }
        self.component_count = count;
        (self.max_across, self.max_down) = (1, 1);
        for index in 0..count {
            self.byte(volume)?;
            let sampling = self.byte(volume)?;
            self.components[index].quant = (self.byte(volume)? as usize).min(TABLES - 1);
            // Une seule composante n'est pas entrelacée : un bloc à la fois, quoi qu'annoncé.
            let (across, down) = if count == 1 { (1, 1) } else { ((sampling >> 4) as usize, (sampling & 0xF) as usize) };
            if !matches!(across, 1 | 2) || !matches!(down, 1 | 2) {
                return None;
            }
            (self.components[index].across, self.components[index].down) = (across, down);
            self.max_across = self.max_across.max(across);
            self.max_down = self.max_down.max(down);
        }
        let longest = self.width.max(self.height);
        self.out_width = (self.width * SIZE / longest).max(1);
        self.out_height = (self.height * SIZE / longest).max(1);
        // Au moins un pixel calculé par pixel affiché.
        let scale = self.width / self.out_width;
        self.reduced = match scale {
            0..=1 => BLOCK_SIZE,
            2..=3 => 4,
            4..=7 => 2,
            _ => 1,
        };
        let mcu_width = BLOCK_SIZE * self.max_across;
        self.mcus_across = (self.width + mcu_width - 1) / mcu_width;
        Some(())
    }

    fn read_quant(&mut self, volume: &mut Volume, mut length: usize) -> Option<()> {
        while length > 0 {
            let info = self.byte(volume)?;
            let wide = info >> 4 != 0;
            let table = (info & 0xF) as usize % TABLES;
            for i in 0..BLOCK {
                let value = if wide { self.word(volume)? } else { self.byte(volume)? as usize };
                self.quant[table][ZIGZAG[i] as usize] = value as u16;
            }
            length = length.checked_sub(1 + BLOCK * if wide { 2 } else { 1 })?;
        }
        Some(())
    }

    fn read_huffman(&mut self, volume: &mut Volume, mut length: usize) -> Option<()> {
        while length > 0 {
            let info = self.byte(volume)?;
            let mut counts = [0usize; MAX_CODE_BITS + 1];
            for bits in 1..=MAX_CODE_BITS {
                counts[bits] = self.byte(volume)? as usize;
            }
            let total: usize = counts.iter().sum();
            if total > 256 {
                return None;
            }
            let mut table = NO_HUFFMAN;
            for i in 0..total {
                table.symbols[i] = self.byte(volume)?;
            }
            let (mut code, mut symbol) = (0i32, 0u16);
            for bits in 1..=MAX_CODE_BITS {
                table.first_code[bits] = code;
                table.first_symbol[bits] = symbol;
                if counts[bits] != 0 {
                    code += counts[bits] as i32;
                    symbol += counts[bits] as u16;
                    table.max_code[bits] = code - 1;
                }
                code <<= 1;
            }
            let index = (info & 0xF) as usize % TABLES;
            if info >> 4 == 0 {
                self.dc[index] = table;
            } else {
                self.ac[index] = table;
            }
            length = length.checked_sub(1 + MAX_CODE_BITS + total)?;
        }
        Some(())
    }

    fn read_scan(&mut self, volume: &mut Volume) -> Option<()> {
        if self.width == 0 || self.byte(volume)? as usize != self.component_count {
            return None;
        }
        for index in 0..self.component_count {
            self.byte(volume)?;
            let tables = self.byte(volume)? as usize;
            self.components[index].dc_table = (tables >> 4) % TABLES;
            self.components[index].ac_table = (tables & 0xF) % TABLES;
            self.components[index].dc = 0;
        }
        self.skip(volume, 3)?;
        self.restart_left = self.restart_interval;
        Some(())
    }

    /// Complète la réserve de bits. Après un marqueur, rend des zéros.
    fn fill_bits(&mut self, volume: &mut Volume) {
        while self.bit_count <= 24 {
            let mut value = 0;
            if self.marker.is_none() {
                match self.byte(volume) {
                    Some(0xFF) => match self.byte(volume) {
                        Some(0) => value = 0xFF,
                        Some(next) => self.marker = Some(next),
                        None => self.marker = Some(EOI),
                    },
                    Some(byte) => value = byte as u32,
                    None => self.marker = Some(EOI),
                }
            }
            self.bits |= value << (24 - self.bit_count);
            self.bit_count += 8;
        }
    }

    fn take_bits(&mut self, count: u32, volume: &mut Volume) -> i32 {
        if count == 0 {
            return 0;
        }
        if self.bit_count < count {
            self.fill_bits(volume);
        }
        let value = self.bits >> (32 - count);
        self.bits <<= count;
        self.bit_count -= count;
        value as i32
    }

    fn symbol(&mut self, table: &Huffman, volume: &mut Volume) -> u8 {
        let mut code = 0;
        for bits in 1..=MAX_CODE_BITS {
            code = code << 1 | self.take_bits(1, volume);
            if code <= table.max_code[bits] {
                let index = table.first_symbol[bits] as i32 + code - table.first_code[bits];
                return table.symbols[index as usize & 0xFF];
            }
        }
        0
    }

    /// Lit `size` bits et leur rend leur signe.
    fn signed(&mut self, size: u32, volume: &mut Volume) -> i32 {
        let value = self.take_bits(size, volume);
        if size != 0 && value < 1 << (size - 1) {
            value - (1 << size) + 1
        } else {
            value
        }
    }

    fn block(&mut self, index: usize, out: &mut [u8; BLOCK], volume: &mut Volume) {
        let component = self.components[index];
        // Lues sur place : les recopier à chaque bloc (près de 600 octets) coûtait un sixième du
        // décodage. Elles ne bougent pas pendant le décodage d'une image.
        let quant = unsafe { &*(&self.quant[component.quant] as *const [u16; BLOCK]) };
        let dc_table = unsafe { &*(&self.dc[component.dc_table] as *const Huffman) };
        let ac_table = &self.ac[component.ac_table] as *const Huffman;
        let n = self.reduced;
        let mut block = [0i32; BLOCK];
        let size = self.symbol(dc_table, volume) as u32;
        let dc = component.dc + self.signed(size, volume);
        self.components[index].dc = dc;
        block[0] = dc * quant[0] as i32;
        let mut position = 1;
        while position < BLOCK {
            // La table ne bouge pas pendant le décodage.
            let symbol = self.symbol(unsafe { &*ac_table }, volume);
            let (run, size) = ((symbol >> 4) as usize, (symbol & 0xF) as u32);
            if size == 0 {
                if run != 15 {
                    break;
                }
                position += 16;
                continue;
            }
            position += run;
            if position >= BLOCK {
                break;
            }
            let place = ZIGZAG[position] as usize;
            let value = self.signed(size, volume);
            if place % BLOCK_SIZE < n && place / BLOCK_SIZE < n {
                block[place] = value * quant[place] as i32;
            }
            position += 1;
        }
        if n == BLOCK_SIZE {
            idct(&block, out);
        } else {
            idct_reduced(&block, n, out);
        }
    }

    fn restart(&mut self, volume: &mut Volume) {
        self.bits = 0;
        self.bit_count = 0;
        // Le marqueur suit les données : on le cherche s'il n'a pas encore été lu.
        while !matches!(self.marker, Some(RST_FIRST..=RST_LAST)) {
            self.marker = None;
            match self.byte(volume) {
                Some(0xFF) => match self.byte(volume) {
                    Some(0) | None => {}
                    next => self.marker = next,
                },
                Some(_) => {}
                None => break,
            }
        }
        self.marker = None;
        for component in &mut self.components {
            component.dc = 0;
        }
        self.restart_left = self.restart_interval;
    }

    /// Valeur d'une composante au pixel (`x`, `y`) d'un groupe de blocs.
    fn sample(&self, blocks: &[[u8; BLOCK]; MAX_BLOCKS], index: usize, x: usize, y: usize) -> i32 {
        let component = &self.components[index];
        let (x, y) = (x * component.across / self.max_across, y * component.down / self.max_down);
        let block = &blocks[(y / BLOCK_SIZE) * component.across + x / BLOCK_SIZE];
        let n = self.reduced;
        block[(y % BLOCK_SIZE) * n / BLOCK_SIZE * n + (x % BLOCK_SIZE) * n / BLOCK_SIZE] as i32
    }

    /// Décode des groupes de blocs de la rangée en cours pendant au plus `budget_ms`, et
    /// s'arrête plus tôt dès que `wanted` le demande (le son a besoin du cœur 0). Au moins un
    /// groupe par appel. Vrai quand l'image est finie. Une rangée entière d'une grande
    /// pochette prenait des dizaines de ms d'un coup sur le vrai lecteur, et le son coupait.
    pub fn step(&mut self, volume: &mut Volume, budget_ms: u32, mut wanted: impl FnMut() -> bool) -> bool {
        let (mcu_width, mcu_height) = (BLOCK_SIZE * self.max_across, BLOCK_SIZE * self.max_down);
        let top = self.mcu_row * mcu_height;
        // Lignes de l'image réduite qui tombent dans cette rangée.
        let first_row = self.out_row;
        let mut end_row = first_row;
        while end_row < self.out_height && end_row * self.height / self.out_height < top + mcu_height {
            end_row += 1;
        }
        let started = minirust_sdk::clock::now_ms();
        self.steps += 1;
        let mut stop = self.across;
        while stop < self.mcus_across && (stop == self.across || (minirust_sdk::clock::now_ms().wrapping_sub(started) < budget_ms && !wanted())) {
            let across = stop;
            stop += 1;
            if self.restart_interval != 0 {
                if self.restart_left == 0 {
                    self.restart(volume);
                }
                self.restart_left -= 1;
            }
            let mut planes = [[[NEUTRAL; BLOCK]; MAX_BLOCKS]; COMPONENTS];
            for index in 0..self.component_count {
                let count = self.components[index].across * self.components[index].down;
                for block in &mut planes[index][..count] {
                    self.block(index, block, volume);
                }
            }
            let left = across * mcu_width;
            while self.out_column < self.out_width {
                let source_x = self.out_column * self.width / self.out_width;
                if source_x >= left + mcu_width {
                    break;
                }
                for row in first_row..end_row {
                    let source_y = row * self.height / self.out_height;
                    let (x, y) = (source_x - left, source_y - top);
                    let value = |index: usize| self.sample(&planes[index], index, x, y);
                    let pixel = if self.component_count == COMPONENTS {
                        to_rgb565(value(0), value(1), value(2))
                    } else {
                        to_rgb565(value(0), NEUTRAL as i32, NEUTRAL as i32)
                    };
                    picture()[row * SIZE + self.out_column] = pixel;
                }
                self.out_column += 1;
            }
        }
        self.across = stop;
        self.working_ms += minirust_sdk::clock::now_ms().wrapping_sub(started);
        if stop < self.mcus_across {
            return false;
        }
        (self.across, self.out_column) = (0, 0);
        self.out_row = end_row;
        self.mcu_row += 1;
        let done = self.mcu_row * mcu_height >= self.height;
        if done {
            let ms = minirust_sdk::clock::now_ms().wrapping_sub(self.started_ms);
            // Titre long : la pochette couvre le début de la ligne.
            let values = [self.steps, self.skipped, self.working_ms, ms];
            crate::engine::trace::status("POCHETTE PAS SAUT DANS MS", &values);
        }
        done
    }

    /// Version `etapes` : un tour où la réserve de son était trop basse pour avancer.
    pub fn note_skipped(&mut self) {
        self.skipped += 1;
    }

    /// Taille de l'image réduite.
    pub fn size(&self) -> (usize, usize) {
        (self.out_width, self.out_height)
    }
}

static mut DECODER: Option<Decoder> = None;
/// À part du décodeur : à zéro au départ, il ne prend pas de place dans l'image.
static mut BUFFER: [u8; BUFFER_BYTES] = [0; BUFFER_BYTES];

fn buffer() -> &'static mut [u8; BUFFER_BYTES] {
    unsafe { &mut *core::ptr::addr_of_mut!(BUFFER) }
}

/// Le décodeur occupe quelques kilo-octets : il vit à part, une seule fois.
fn decoder() -> &'static mut Decoder {
    let slot = unsafe { &mut *core::ptr::addr_of_mut!(DECODER) };
    slot.get_or_insert_with(|| Decoder {
        file: File::new(&Entry::EMPTY),
        end: 0,
        steps: 0,
        working_ms: 0,
        skipped: 0,
        started_ms: 0,
        at: 0,
        filled: 0,
        bits: 0,
        bit_count: 0,
        marker: None,
        quant: [[1; BLOCK]; TABLES],
        dc: [NO_HUFFMAN; TABLES],
        ac: [NO_HUFFMAN; TABLES],
        components: [Component::default(); COMPONENTS],
        restart_interval: 0,
        restart_left: 0,
        width: 0,
        height: 0,
        out_width: 0,
        out_height: 0,
        component_count: 0,
        max_across: 1,
        max_down: 1,
        mcus_across: 0,
        mcu_row: 0,
        out_row: 0,
        across: 0,
        out_column: 0,
        reduced: BLOCK_SIZE,
    })
}
