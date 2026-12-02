//! Lecture d'un fichier à n'importe quelle position.
//!
//! Plusieurs curseurs indépendants sont possibles sur le même fichier : les
//! conteneurs MP4 lisent en parallèle leurs tables et leurs données.
use super::fat::{Entry, Volume};
use minirust_sdk::mmc::SECTOR;

pub const MAX_CURSORS: usize = 4;
const NO_SECTOR: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Cursor {
    position: u32,
    cluster: u32,
    /// Rang de `cluster` dans le fichier.
    cluster_rank: u32,
}

pub struct File {
    first_cluster: u32,
    size: u32,
    cursors: [Cursor; MAX_CURSORS],
    sector: [u8; SECTOR],
    sector_lba: u32,
}

impl File {
    pub fn new(entry: &Entry) -> File {
        let start = Cursor { position: 0, cluster: entry.cluster, cluster_rank: 0 };
        File {
            first_cluster: entry.cluster,
            size: entry.size,
            cursors: [start; MAX_CURSORS],
            sector: [0; SECTOR],
            sector_lba: NO_SECTOR,
        }
    }

    pub fn size(&self) -> u32 {
        self.size
    }

    pub fn position(&self, cursor: usize) -> u32 {
        self.cursors[cursor % MAX_CURSORS].position
    }

    pub fn seek(&mut self, cursor: usize, position: u32) {
        self.cursors[cursor % MAX_CURSORS].position = position;
    }

    /// Amène le curseur sur le cluster de sa position. Faux si le fichier s'arrête avant.
    fn walk(&mut self, cursor: usize, volume: &mut Volume) -> bool {
        let wanted = self.cursors[cursor].position / volume.cluster_bytes();
        if wanted < self.cursors[cursor].cluster_rank {
            self.cursors[cursor].cluster = self.first_cluster;
            self.cursors[cursor].cluster_rank = 0;
        }
        while self.cursors[cursor].cluster_rank < wanted {
            let Some(next) = volume.next_cluster(self.cursors[cursor].cluster) else { return false };
            self.cursors[cursor].cluster = next;
            self.cursors[cursor].cluster_rank += 1;
        }
        true
    }

    /// Lit au plus un secteur, ou plusieurs secteurs entiers d'un cluster, et avance le
    /// curseur. Renvoie le nombre d'octets lus, 0 à la fin du fichier. `out` peut être plus
    /// grand, ou viser une autre RAM.
    pub fn read(&mut self, cursor: usize, volume: &mut Volume, out: *mut u8, wanted: usize) -> usize {
        let cursor = cursor % MAX_CURSORS;
        let position = self.cursors[cursor].position;
        if position >= self.size || !self.walk(cursor, volume) {
            return 0;
        }
        let in_cluster = position % volume.cluster_bytes();
        let lba = volume.cluster_lba(self.cursors[cursor].cluster) + in_cluster / SECTOR as u32;
        // Secteurs entiers demandés : d'une seule commande, jusqu'à la fin du cluster.
        let whole = (wanted / SECTOR)
            .min(((volume.cluster_bytes() - in_cluster) / SECTOR as u32) as usize)
            .min(((self.size - position) / SECTOR as u32) as usize);
        if in_cluster as usize % SECTOR == 0 && whole >= 2 {
            let out = unsafe { core::slice::from_raw_parts_mut(out, whole * SECTOR) };
            if !volume.read_sectors(lba, out) {
                return 0;
            }
            self.cursors[cursor].position += (whole * SECTOR) as u32;
            return whole * SECTOR;
        }
        if lba != self.sector_lba {
            self.sector_lba = NO_SECTOR;
            if !volume.read_sector(lba, &mut self.sector) {
                return 0;
            }
            self.sector_lba = lba;
        }
        let offset = in_cluster as usize % SECTOR;
        let count = wanted.min(SECTOR - offset).min((self.size - position) as usize);
        unsafe { core::ptr::copy_nonoverlapping(self.sector[offset..].as_ptr(), out, count) };
        self.cursors[cursor].position += count as u32;
        count
    }

    /// Remplit tout `out` si possible, et renvoie le nombre d'octets lus.
    pub fn read_all(&mut self, cursor: usize, volume: &mut Volume, out: &mut [u8]) -> usize {
        let mut done = 0;
        while done < out.len() {
            let count = self.read(cursor, volume, out[done..].as_mut_ptr(), out.len() - done);
            if count == 0 {
                break;
            }
            done += count;
        }
        done
    }
}
