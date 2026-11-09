//! Lecture du système de fichiers FAT32, sur la mémoire interne ou une carte SD.
//!
//! Le disque est une suite de secteurs. La FAT est une table qui dit, pour chaque
//! bloc (« cluster ») d'un fichier, quel est le bloc suivant. Un dossier est un
//! fichier spécial qui contient des entrées de 32 octets.
//! La table de partitions (MBR) se trouve au secteur 0 d'une carte SD, et à un
//! endroit fixe sur la mémoire interne, après les firmwares.
use echo_sdk::mmc::{Host, SECTOR};

/// Emplacement du MBR sur la mémoire interne.
pub const INTERNAL_MBR: u32 = 0xA6000;
/// Emplacement du MBR sur une carte SD.
pub const CARD_MBR: u32 = 0;
const FSINFO_FREE: usize = 488;
const FSINFO_UNKNOWN: u32 = 0xFFFF_FFFF;
const END_OF_CHAIN: u32 = 0x0FFF_FFF8;
const ATTR_DIRECTORY: u8 = 0x10;
const ATTR_LONG_NAME: u8 = 0x0F;
const ATTR_VOLUME: u8 = 0x08;
const ENTRY_BYTES: usize = 32;
/// Partie du nom gardée pour l'affichage.
pub const NAME_CHARS: usize = 96;
/// Un nom long FAT fait au plus 255 caractères.
const LONG_NAME_CHARS: usize = 260;
const EXTENSION_CHARS: usize = 6;

fn le16(b: &[u8]) -> u32 {
    b[0] as u32 | (b[1] as u32) << 8
}

fn le32(b: &[u8]) -> u32 {
    le16(b) | le16(&b[2..]) << 16
}

pub struct Volume {
    info_lba: u32,
    total_sectors: u32,
    host: Host,
    fat: u32,
    data: u32,
    per_cluster: u32,
    root: u32,
    sector: [u8; SECTOR],
    /// Dernier secteur de FAT lu : suivre un fichier y revient sans cesse.
    fat_sector: [u8; SECTOR],
    fat_lba: u32,
}

#[derive(Clone, Copy)]
/// Une entrée de dossier. Le nom est en UTF-16, comme sur le disque.
pub struct Entry {
    pub name: [u16; NAME_CHARS],
    pub name_len: usize,
    /// Fin du nom, gardée à part : un nom très long ne perd pas son extension.
    tail: [u16; EXTENSION_CHARS],
    tail_len: usize,
    pub cluster: u32,
    pub size: u32,
    pub directory: bool,
    /// Position de l'entrée dans son dossier, en octets : de quoi la relire plus tard.
    pub offset: u32,
}

impl Entry {
    pub const EMPTY: Entry = Entry {
        name: [0; NAME_CHARS],
        name_len: 0,
        tail: [0; EXTENSION_CHARS],
        tail_len: 0,
        cluster: 0,
        size: 0,
        directory: false,
        offset: 0,
    };

    fn set_name(&mut self, name: &[u16]) {
        let kept = name.len().min(NAME_CHARS);
        self.name[..kept].copy_from_slice(&name[..kept]);
        self.name_len = kept;
        let tail = name.len().min(EXTENSION_CHARS);
        self.tail[..tail].copy_from_slice(&name[name.len() - tail..]);
        self.tail_len = tail;
    }

    pub fn name(&self) -> &[u16] {
        &self.name[..self.name_len]
    }

    /// Nom court 8.3 : huit caractères, trois d'extension, complétés par des espaces.
    fn set_short_name(&mut self, raw: &[u8]) {
        let mut name = [0u16; 12];
        let mut length = 0;
        let (base, extension) = raw.split_at(8);
        let dot = extension[0] != b' ';
        let dotted = base.iter().filter(|b| **b != b' ').chain(dot.then_some(&b'.')).chain(extension.iter().filter(|b| **b != b' '));
        for b in dotted {
            name[length] = *b as u16;
            length += 1;
        }
        self.set_name(&name[..length]);
    }

    /// Vrai pour les entrées `.` et `..`.
    fn is_dot(&self) -> bool {
        let dot = b'.' as u16;
        matches!(self.name(), [a] if *a == dot) || matches!(self.name(), [a, b] if *a == dot && *b == dot)
    }

    pub fn has_extension(&self, ext: &[u8]) -> bool {
        let tail = &self.tail[..self.tail_len];
        let lower = |c: u16| if (b'A' as u16..=b'Z' as u16).contains(&c) { c + 32 } else { c };
        tail.len() >= ext.len() && tail[tail.len() - ext.len()..].iter().zip(ext).all(|(c, e)| lower(*c) == *e as u16)
    }
}

impl Volume {
    pub fn open(host: Host, mbr: u32) -> Option<Volume> {
        let mut s = [0u8; SECTOR];
        host.read(mbr, &mut s).ok()?;
        let start = mbr + le32(&s[0x1C6..]);
        host.read(start, &mut s).ok()?;
        if s[510] != 0x55 || s[511] != 0xAA {
            return None;
        }
        let reserved = le16(&s[14..]);
        let fat_sectors = le32(&s[36..]);
        let info_lba = start + le16(&s[48..]);
        let total_sectors = le32(&s[32..]);
        Some(Volume {
            host,
            info_lba,
            total_sectors,
            fat: start + reserved,
            data: start + reserved + s[16] as u32 * fat_sectors,
            per_cluster: s[13] as u32,
            root: le32(&s[44..]),
            sector: [0; SECTOR],
            fat_sector: [0; SECTOR],
            fat_lba: 0,
        })
    }

    pub fn root(&self) -> u32 {
        self.root
    }

    /// Taille du volume en secteurs.
    pub fn total_sectors(&self) -> u32 {
        self.total_sectors
    }

    /// Clusters libres d'après le volume, s'il le sait.
    pub fn free_sectors(&self) -> Option<u32> {
        let mut s = [0u8; SECTOR];
        self.host.read(self.info_lba, &mut s).ok()?;
        let free = le32(&s[FSINFO_FREE..]);
        (free != FSINFO_UNKNOWN).then_some(free.saturating_mul(self.per_cluster))
    }

    pub(super) fn next_cluster(&mut self, cluster: u32) -> Option<u32> {
        let at = self.fat + cluster / 128;
        if at != self.fat_lba {
            self.host.read(at, &mut self.fat_sector).ok()?;
            self.fat_lba = at;
        }
        let next = le32(&self.fat_sector[(cluster as usize % 128) * 4..]) & 0x0FFF_FFFF;
        (next >= 2 && next < END_OF_CHAIN).then_some(next)
    }

    pub(super) fn cluster_lba(&self, cluster: u32) -> u32 {
        self.data + (cluster - 2) * self.per_cluster
    }

    pub(super) fn cluster_bytes(&self) -> u32 {
        self.per_cluster * SECTOR as u32
    }

    pub(super) fn read_sector(&self, lba: u32, out: &mut [u8; SECTOR]) -> bool {
        self.host.read(lba, out).is_ok()
    }

    /// Appelle `found` pour chaque entrée d'un dossier à partir de l'octet `start`, avec le
    /// nom long s'il existe. Quand `found` renvoie faux, s'arrête et renvoie la position
    /// de la suite ; `None` signifie que le dossier est fini.
    pub fn list_from(&mut self, mut cluster: u32, start: u32, mut found: impl FnMut(Entry) -> bool) -> Option<u32> {
        let mut long = [0u16; LONG_NAME_CHARS];
        let mut long_len = 0;
        let mut first = None;
        let cluster_bytes = self.cluster_bytes();
        for _ in 0..start / cluster_bytes {
            cluster = self.next_cluster(cluster)?;
        }
        let mut at = start - start % cluster_bytes;
        loop {
            for s in 0..self.per_cluster {
                let lba = self.cluster_lba(cluster) + s;
                if self.host.read(lba, &mut self.sector).is_err() {
                    return None;
                }
                let sector = self.sector;
                for e in sector.chunks_exact(ENTRY_BYTES) {
                    let offset = at;
                    at += ENTRY_BYTES as u32;
                    if offset < start {
                        continue;
                    }
                    if e[0] == 0 {
                        return None;
                    }
                    if e[0] == 0xE5 {
                        long_len = 0;
                        first = None;
                        continue;
                    }
                    if e[11] == ATTR_LONG_NAME {
                        let seq = (e[0] & 0x1F) as usize;
                        if e[0] & 0x40 != 0 {
                            long_len = 0;
                            first = Some(offset);
                        }
                        for (i, o) in [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30].iter().enumerate() {
                            let pos = (seq.max(1) - 1) * 13 + i;
                            let c = le16(&e[*o..]);
                            if c == 0 || c == 0xFFFF || pos >= LONG_NAME_CHARS {
                                continue;
                            }
                            long[pos] = c as u16;
                            long_len = long_len.max(pos + 1);
                        }
                        continue;
                    }
                    if e[11] & ATTR_VOLUME != 0 {
                        long_len = 0;
                        first = None;
                        continue;
                    }
                    let mut entry = Entry {
                        cluster: le16(&e[20..]) << 16 | le16(&e[26..]),
                        size: le32(&e[28..]),
                        directory: e[11] & ATTR_DIRECTORY != 0,
                        offset: first.take().unwrap_or(offset),
                        ..Entry::EMPTY
                    };
                    if long_len > 0 {
                        entry.set_name(&long[..long_len]);
                    } else {
                        entry.set_short_name(&e[..11]);
                    }
                    long_len = 0;
                    if !entry.is_dot() && !found(entry) {
                        return Some(at);
                    }
                }
            }
            cluster = self.next_cluster(cluster)?;
        }
    }

    /// Relit l'entrée rangée à `offset` dans un dossier.
    pub fn entry_at(&mut self, folder: u32, offset: u32) -> Option<Entry> {
        let mut result = None;
        self.list_from(folder, offset, |entry| {
            result = Some(entry);
            false
        });
        result
    }
}
