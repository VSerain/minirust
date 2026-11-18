//! Lecture du système de fichiers FAT32 ou exFAT, sur la mémoire interne ou une carte SD.
//!
//! L'exFAT (cartes de 64 Go et plus, et toute carte formatée ainsi) n'est que lu. Ses
//! dossiers sont faits de groupes d'entrées : une entrée de fichier (`0x85`), une entrée de
//! flux (`0xC0` : premier cluster, taille) et des entrées de nom (`0xC1`). Un fichier peut y
//! être rangé d'un seul tenant, sans chaîne dans la FAT : son numéro de cluster porte alors
//! `CONTIGUOUS`, et le cluster suivant est simplement le numéro suivant. Pour un dossier, le
//! numéro porte aussi sa longueur en clusters (`RUN`) : un dossier plein n'a pas d'entrée de
//! fin, et sa lecture filait sinon à travers toute la carte (blocage sur le vrai lecteur).
//!
//! Le disque est une suite de secteurs. La FAT est une table qui dit, pour chaque
//! bloc (« cluster ») d'un fichier, quel est le bloc suivant. Un dossier est un
//! fichier spécial qui contient des entrées de 32 octets.
//! La table de partitions (MBR) se trouve au secteur 0 d'une carte SD, et à un
//! endroit fixe sur la mémoire interne, après les firmwares.
use echo_sdk::mmc::{Host, SECTOR};

/// Emplacement du MBR sur une carte SD.
pub const CARD_MBR: u32 = 0;
/// Type de système de fichiers écrit dans l'en-tête d'un volume FAT32.
const FAT32_LABEL_AT: usize = 82;
const FSINFO_FREE: usize = 488;
const FSINFO_UNKNOWN: u32 = 0xFFFF_FFFF;
/// Entrée exFAT de la carte d'occupation des clusters.
const EXFAT_BITMAP: u8 = 0x81;
/// 2 Mo de carte d'occupation : 512 Go en clusters de 32 Ko. Au-delà, le début suffit.
const MAX_BITMAP_SECTORS: u32 = 4096;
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
/// Signature d'un volume exFAT, à l'octet 3 de son en-tête.
const EXFAT_LABEL: &[u8; 8] = b"EXFAT   ";
const EXFAT_LABEL_AT: usize = 3;
/// Bit de poids fort d'un numéro de cluster exFAT : fichier ou dossier d'un seul tenant.
/// Le reste du firmware ne voit qu'un `u32`.
pub const CONTIGUOUS: u32 = 1 << 31;
/// Avec `CONTIGUOUS`, bits 24 à 30 : clusters restants du dossier, celui-ci compris (au plus
/// 127). 0 pour un fichier, dont la taille borne la lecture. Le numéro réel tient alors sur
/// 24 bits : jusqu'à 16 millions de clusters, 2 To en clusters de 128 Ko.
const RUN_SHIFT: u32 = 24;
const RUN_MASK: u32 = 0x7F << RUN_SHIFT;
const MAX_RUN: u32 = 0x7F;
const CONTIGUOUS_NUMBER: u32 = (1 << RUN_SHIFT) - 1;

/// Numéro réel d'un cluster, sans les marques exFAT.
fn number(cluster: u32) -> u32 {
    if cluster & CONTIGUOUS != 0 { cluster & CONTIGUOUS_NUMBER } else { cluster }
}
const EXFAT_FILE: u8 = 0x85;
const EXFAT_STREAM: u8 = 0xC0;
const EXFAT_NAME: u8 = 0xC1;
const EXFAT_IN_USE: u8 = 0x80;
const EXFAT_NO_FAT_CHAIN: u8 = 0x02;
const EXFAT_NAME_CHARS_PER_ENTRY: usize = 15;
/// Pourcentage d'occupation inconnu, dans l'en-tête exFAT.
const EXFAT_PERCENT_UNKNOWN: u8 = 0xFF;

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
    /// Volume exFAT : dossiers en groupes d'entrées, pas de FSInfo.
    exfat: bool,
    /// exFAT : pourcentage d'occupation donné par l'en-tête.
    percent_used: u8,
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
        // Sans table de partitions, le secteur 0 est déjà l'en-tête du volume.
        let bare = &s[FAT32_LABEL_AT..FAT32_LABEL_AT + 5] == b"FAT32" || &s[EXFAT_LABEL_AT..EXFAT_LABEL_AT + 8] == EXFAT_LABEL;
        let start = if bare { mbr } else { mbr + le32(&s[0x1C6..]) };
        host.read(start, &mut s).ok()?;
        if s[510] != 0x55 || s[511] != 0xAA {
            return None;
        }
        if &s[EXFAT_LABEL_AT..EXFAT_LABEL_AT + 8] == EXFAT_LABEL {
            return Self::open_exfat(host, start, &s);
        }
        // Une carte en FAT16, ou un en-tête illisible : 0 secteur par cluster faisait
        // paniquer sur le vrai lecteur.
        let per_cluster = s[13] as u32;
        if le16(&s[11..]) != SECTOR as u32 || !per_cluster.is_power_of_two() || s[16] == 0 || le16(&s[22..]) != 0 {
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
            per_cluster,
            root: le32(&s[44..]),
            sector: [0; SECTOR],
            fat_sector: [0; SECTOR],
            fat_lba: 0,
            exfat: false,
            percent_used: EXFAT_PERCENT_UNKNOWN,
        })
    }

    /// En-tête exFAT : décalages de la FAT et des données comptés depuis le début du volume,
    /// tailles en puissances de deux.
    fn open_exfat(host: Host, start: u32, s: &[u8; SECTOR]) -> Option<Volume> {
        let bytes_shift = s[108];
        let cluster_shift = s[109];
        if 1usize << bytes_shift != SECTOR || cluster_shift > 16 {
            return None;
        }
        let length = le32(&s[72..]) as u64 | (le32(&s[76..]) as u64) << 32;
        Some(Volume {
            host,
            info_lba: 0,
            total_sectors: length.min(u32::MAX as u64) as u32,
            fat: start + le32(&s[80..]),
            data: start + le32(&s[88..]),
            per_cluster: 1 << cluster_shift,
            root: le32(&s[96..]),
            sector: [0; SECTOR],
            fat_sector: [0; SECTOR],
            fat_lba: 0,
            exfat: true,
            percent_used: s[112],
        })
    }

    pub fn root(&self) -> u32 {
        self.root
    }

    /// Nom du système de fichiers, pour l'écran de démarrage.
    pub fn kind(&self) -> &'static str {
        if self.exfat { "EXFAT" } else { "FAT32" }
    }

    /// Taille du volume en secteurs.
    pub fn total_sectors(&self) -> u32 {
        self.total_sectors
    }

    /// Clusters libres d'après le volume, s'il le sait.
    pub fn free_sectors(&self) -> Option<u32> {
        if self.exfat {
            // Pas de FSInfo : l'en-tête donne un pourcentage, à défaut d'un compte exact.
            let used = self.percent_used;
            return (used <= 100).then(|| (self.total_sectors as u64 * (100 - used) as u64 / 100) as u32);
        }
        let mut s = [0u8; SECTOR];
        self.host.read(self.info_lba, &mut s).ok()?;
        let free = le32(&s[FSINFO_FREE..]);
        (free != FSINFO_UNKNOWN).then_some(free.saturating_mul(self.per_cluster))
    }

    /// Passe à `mix` ce qui change quand un fichier est ajouté, retiré ou modifié :
    /// clusters libres et prochain libre (FSInfo) en FAT32, carte d'occupation en exFAT.
    /// Quelques secteurs seulement, au lieu de parcourir tous les dossiers.
    pub fn allocation(&mut self, mix: &mut dyn FnMut(&[u8])) {
        let mut s = [0u8; SECTOR];
        if !self.exfat {
            if self.read_sector(self.info_lba, &mut s) {
                mix(&s[FSINFO_FREE..FSINFO_FREE + 8]);
            }
            return;
        }
        // L'entrée 0x81 de la racine dit où est la carte d'occupation, d'un seul tenant.
        let root = self.cluster_lba(self.root);
        for sector in 0..self.per_cluster {
            if !self.read_sector(root + sector, &mut s) {
                return;
            }
            let Some(at) = (0..SECTOR).step_by(32).take_while(|at| s[*at] != 0).find(|at| s[*at] == EXFAT_BITMAP) else {
                if s.iter().step_by(32).any(|kind| *kind == 0) {
                    return;
                }
                continue;
            };
            let first = self.cluster_lba(le32(&s[at + 20..]));
            let sectors = le32(&s[at + 24..]).div_ceil(SECTOR as u32).min(MAX_BITMAP_SECTORS);
            for i in 0..sectors {
                if !self.read_sector(first + i, &mut s) {
                    return;
                }
                mix(&s);
            }
            return;
        }
    }

    pub(super) fn next_cluster(&mut self, cluster: u32) -> Option<u32> {
        if cluster & CONTIGUOUS != 0 {
            // D'un seul tenant : le suivant est le numéro suivant. Un fichier s'arrête à sa
            // taille, un dossier à sa longueur.
            return match (cluster & RUN_MASK) >> RUN_SHIFT {
                0 => Some(cluster + 1),
                1 => None,
                left => Some(((cluster & !RUN_MASK) + 1) | (left - 1) << RUN_SHIFT),
            };
        }
        let at = self.fat + cluster / 128;
        if at != self.fat_lba {
            self.host.read(at, &mut self.fat_sector).ok()?;
            self.fat_lba = at;
        }
        let next = le32(&self.fat_sector[(cluster as usize % 128) * 4..]) & 0x0FFF_FFFF;
        (next >= 2 && next < END_OF_CHAIN).then_some(next)
    }

    pub(super) fn cluster_lba(&self, cluster: u32) -> u32 {
        self.data + (number(cluster) - 2) * self.per_cluster
    }

    pub(super) fn cluster_bytes(&self) -> u32 {
        self.per_cluster * SECTOR as u32
    }

    pub(super) fn read_sector(&self, lba: u32, out: &mut [u8; SECTOR]) -> bool {
        let started = crate::engine::profile::begin();
        let ok = self.host.read(lba, out).is_ok();
        crate::engine::profile::end(crate::engine::profile::Part::Storage, started);
        if !ok {
            crate::engine::trace::status("FICHIER: LECTURE EN ECHEC, LBA", &[lba]);
        }
        ok
    }

    /// Lit plusieurs secteurs consécutifs d'une seule commande.
    pub(super) fn read_sectors(&self, lba: u32, out: &mut [u8]) -> bool {
        let started = crate::engine::profile::begin();
        let ok = self.host.read_blocks(lba, out).is_ok();
        crate::engine::profile::end(crate::engine::profile::Part::Storage, started);
        if !ok {
            crate::engine::trace::status("FICHIER: LECTURE EN ECHEC, LBA", &[lba]);
        }
        ok
    }

    /// Appelle `found` pour chaque entrée d'un dossier à partir de l'octet `start`, avec le
    /// nom long s'il existe. Quand `found` renvoie faux, s'arrête et renvoie la position
    /// de la suite ; `None` signifie que le dossier est fini.
    pub fn list_from(&mut self, cluster: u32, start: u32, mut found: impl FnMut(Entry) -> bool) -> Option<u32> {
        // Une seule copie de chaque parcours, quel que soit l'appelant : la place du code
        // est comptée.
        let found: &mut dyn FnMut(Entry) -> bool = &mut found;
        // Un dossier exFAT vide n'a pas de cluster : rien à lire.
        if number(cluster) < 2 {
            return None;
        }
        if self.exfat {
            return self.list_exfat(cluster, start, found);
        }
        self.list_fat32(cluster, start, found)
    }

    fn list_fat32(&mut self, mut cluster: u32, start: u32, found: &mut dyn FnMut(Entry) -> bool) -> Option<u32> {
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
                    crate::engine::trace::status("DOSSIER: LECTURE EN ECHEC, LBA", &[lba]);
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

    /// Dossier exFAT : chaque fichier est un groupe d'entrées, rendu une fois complet. Sa
    /// position est celle de son entrée `0x85`, d'où l'on peut le relire.
    fn list_exfat(&mut self, mut cluster: u32, start: u32, found: &mut dyn FnMut(Entry) -> bool) -> Option<u32> {
        let mut name = [0u16; LONG_NAME_CHARS];
        let mut name_len = 0;
        let mut wanted_chars = 0;
        let mut secondaries = 0u32;
        let mut entry = Entry::EMPTY;
        let cluster_bytes = self.cluster_bytes();
        for _ in 0..start / cluster_bytes {
            cluster = self.next_cluster(cluster)?;
        }
        let mut at = start - start % cluster_bytes;
        loop {
            for s in 0..self.per_cluster {
                let lba = self.cluster_lba(cluster) + s;
                if self.host.read(lba, &mut self.sector).is_err() {
                    crate::engine::trace::status("DOSSIER: LECTURE EN ECHEC, LBA", &[lba]);
                    return None;
                }
                let sector = self.sector;
                for e in sector.chunks_exact(ENTRY_BYTES) {
                    let offset = at;
                    at += ENTRY_BYTES as u32;
                    if offset < start {
                        continue;
                    }
                    let kind = e[0];
                    if kind == 0 {
                        return None;
                    }
                    if kind & EXFAT_IN_USE == 0 {
                        secondaries = 0;
                        continue;
                    }
                    match kind {
                        EXFAT_FILE => {
                            secondaries = e[1] as u32;
                            entry = Entry { directory: le16(&e[4..]) & ATTR_DIRECTORY as u32 != 0, offset, ..Entry::EMPTY };
                            name_len = 0;
                            wanted_chars = 0;
                            continue;
                        }
                        _ if secondaries == 0 => continue,
                        EXFAT_STREAM => {
                            let first = le32(&e[20..]);
                            let size = le32(&e[24..]) as u64 | (le32(&e[28..]) as u64) << 32;
                            entry.size = size.min(u32::MAX as u64) as u32;
                            entry.cluster = if e[1] & EXFAT_NO_FAT_CHAIN == 0 {
                                first
                            } else if first > CONTIGUOUS_NUMBER {
                                // Au-delà de ce que le numéro peut porter : laissé de côté.
                                0
                            } else if entry.directory {
                                let clusters = size.div_ceil(cluster_bytes as u64).clamp(1, MAX_RUN as u64) as u32;
                                CONTIGUOUS | clusters << RUN_SHIFT | first
                            } else {
                                CONTIGUOUS | first
                            };
                            wanted_chars = (e[3] as usize).min(LONG_NAME_CHARS);
                        }
                        EXFAT_NAME => {
                            for i in 0..EXFAT_NAME_CHARS_PER_ENTRY {
                                if name_len < wanted_chars {
                                    name[name_len] = le16(&e[2 + 2 * i..]) as u16;
                                    name_len += 1;
                                }
                            }
                        }
                        _ => {}
                    }
                    secondaries -= 1;
                    if secondaries == 0 && name_len > 0 {
                        entry.set_name(&name[..name_len]);
                        if !found(entry) {
                            return Some(at);
                        }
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
