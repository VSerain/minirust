//! Les deux supports du lecteur : mémoire interne et carte SD.
use super::fat::{Entry, Volume, CARD_MBR, INTERNAL_MBR};
use echo_sdk::mmc::{self, Host, EMMC, SD};

const MAX_DEPTH: usize = 16;
const ENTRIES_PER_READ: usize = 8;
const FNV_START: u32 = 0x811C_9DC5;
const FNV_PRIME: u32 = 0x0100_0193;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Drive {
    Internal = 0,
    Card = 1,
}

pub struct Drives {
    internal: Option<Volume>,
    card: Option<Volume>,
}

fn open_card() -> Option<Volume> {
    if !mmc::card_present() {
        return None;
    }
    let host = Host { base: SD };
    host.init_sd().ok()?;
    Volume::open(host, CARD_MBR)
}

impl Drives {
    pub fn open() -> Drives {
        let host = Host { base: EMMC };
        // Le modèle 8 Go a une eMMC, le 512 Mo une SD NAND sur le même contrôleur.
        let ready = host.init_emmc().or_else(|_| host.init_sd()).is_ok();
        let internal = ready.then(|| Volume::open(host, INTERNAL_MBR)).flatten();
        Drives { internal, card: open_card() }
    }

    pub fn card_inserted(&self) -> bool {
        mmc::card_present()
    }

    /// Empreinte du contenu d'un support : noms et tailles de tous ses fichiers. Zéro s'il
    /// est absent. Elle dit si la médiathèque est encore juste.
    pub fn signature(&mut self, drive: Drive) -> u32 {
        let Some(volume) = self.volume(drive) else { return 0 };
        let mut hash = FNV_START;
        let mut stack = [(0u32, 0u32); MAX_DEPTH];
        stack[0] = (volume.root(), 0);
        let mut depth = 1;
        while depth > 0 {
            let (folder, start) = stack[depth - 1];
            let mut batch = [Entry::EMPTY; ENTRIES_PER_READ];
            let mut found = 0;
            let next = volume.list_from(folder, start, |entry| {
                batch[found] = entry;
                found += 1;
                found < ENTRIES_PER_READ
            });
            match next {
                Some(position) => stack[depth - 1].1 = position,
                None => depth -= 1,
            }
            for entry in &batch[..found] {
                entry.name().iter().for_each(|c| hash = (hash ^ *c as u32).wrapping_mul(FNV_PRIME));
                hash = (hash ^ entry.size).wrapping_mul(FNV_PRIME);
                if entry.directory && depth < MAX_DEPTH {
                    stack[depth] = (entry.cluster, 0);
                    depth += 1;
                }
            }
        }
        hash.max(1)
    }

    /// Le volume d'un support, s'il est lisible.
    pub fn volume(&mut self, drive: Drive) -> Option<&mut Volume> {
        match drive {
            Drive::Internal => self.internal.as_mut(),
            Drive::Card => {
                // La carte a pu être insérée ou retirée depuis le dernier passage.
                if !mmc::card_present() {
                    self.card = None;
                } else if self.card.is_none() {
                    self.card = open_card();
                }
                self.card.as_mut()
            }
        }
    }
}
