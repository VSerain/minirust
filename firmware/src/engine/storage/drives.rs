//! Les deux supports du lecteur : mémoire interne et carte SD.
use super::fat::{Entry, Volume, CARD_MBR, EXFAT_LABEL, EXFAT_LABEL_AT, FAT32_LABEL_AT};
use super::layout;
use minirust_sdk::clock;
use minirust_sdk::mmc::{self, Host, EMMC, SD, SECTOR};
use minirust_sdk::usb::storage::{Lun, LUNS};

fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// Un support vu par le PC : de son MBR (ou de l'en-tête de son volume, sans table de
/// partitions) à la fin de son volume. Rien avant `first` n'est atteignable.
fn usb_lun(host: Host, first: u32) -> Option<Lun> {
    let mut s = [0u8; SECTOR];
    host.read(first, &mut s).ok()?;
    if s[510] != 0x55 || s[511] != 0xAA {
        return None;
    }
    let sectors = if &s[FAT32_LABEL_AT..FAT32_LABEL_AT + 5] == b"FAT32" {
        le32(&s[32..])
    } else if &s[EXFAT_LABEL_AT..EXFAT_LABEL_AT + 8] == EXFAT_LABEL {
        le32(&s[72..]).max(if le32(&s[76..]) != 0 { u32::MAX } else { 0 })
    } else {
        // Table de partitions : jusqu'à la fin de la dernière.
        (0..4).map(|i| 0x1BE + 16 * i).filter(|at| s[at + 4] != 0).map(|at| le32(&s[at + 8..]).saturating_add(le32(&s[at + 12..]))).max()?
    };
    (sectors > 0).then_some(Lun { host, first, sectors })
}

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
    /// Vrai si la carte en place n'a pas pu s'ouvrir : on ne réessaie qu'après son retrait,
    /// sinon chaque accès bloquerait l'interface.
    card_failed: bool,
    /// Comment la mémoire interne a répondu : pour l'écran de démarrage.
    pub report: InternalReport,
}

/// Ce que l'initialisation de la mémoire interne a donné, protocole par protocole.
#[derive(Clone, Copy)]
pub struct InternalReport {
    /// Échec en eMMC : commande et erreur. `None` si l'eMMC a répondu.
    pub emmc: Option<(u32, mmc::Error)>,
    /// Échec en SD, essayé seulement si l'eMMC a échoué.
    pub sd: Option<(u32, mmc::Error)>,
    /// Le protocole qui a marché.
    pub kind: Option<&'static str>,
}

fn failure(result: Result<(), mmc::Error>) -> Option<(u32, mmc::Error)> {
    result.err().map(|e| mmc::last_failure().unwrap_or((u32::MAX & 0xFF, e)))
}

/// Une carte qui vient d'arriver : le contact de présence se ferme avant qu'elle soit bien
/// en place et alimentée. Sur le vrai lecteur, ouverte aussitôt, elle se lisait de travers
/// et paraissait vide.
const CARD_SETTLE_MS: u32 = 300;
const CARD_OPEN_TRIES: u32 = 3;

fn open_card() -> Option<Volume> {
    for _ in 0..CARD_OPEN_TRIES {
        if !mmc::card_present() {
            return None;
        }
        let host = Host { base: SD };
        if host.init_sd().is_ok() {
            if let Some(volume) = Volume::open(host, CARD_MBR) {
                return Some(volume);
            }
        }
        clock::delay_ms(CARD_SETTLE_MS);
    }
    None
}

impl Drives {
    pub fn open() -> Drives {
        let host = Host { base: EMMC };
        // Le modèle 8 Go a une eMMC, le 512 Mo une SD NAND sur le même contrôleur.
        let emmc = failure(host.init_emmc());
        let sd = if emmc.is_some() { failure(host.init_sd()) } else { None };
        let kind = match (emmc, sd) {
            (None, _) => Some("EMMC"),
            (Some(_), None) => Some("SD"),
            _ => None,
        };
        // L'IDB dit où commence le volume utilisateur, comme pour l'origine.
        let internal = kind.and_then(|_| {
            layout::read();
            Volume::open(host, layout::mbr())
        });
        let card = open_card();
        Drives { internal, card_failed: card.is_none() && mmc::card_present(), card, report: InternalReport { emmc, sd, kind } }
    }

    /// Les supports présentés au PC en stockage de masse : mémoire interne (seulement si l'IDB
    /// dit où commence son volume : sinon on risquerait d'ouvrir la zone système), carte SD.
    pub fn usb_luns(&mut self) -> [Option<Lun>; LUNS] {
        let internal = (self.internal.is_some() && layout::system_mib().is_some()).then(|| usb_lun(Host { base: EMMC }, layout::mbr())).flatten();
        let card = self.volume(Drive::Card).is_some().then(|| usb_lun(Host { base: SD }, CARD_MBR)).flatten();
        [internal, card]
    }

    pub fn card_inserted(&self) -> bool {
        mmc::card_present()
    }

    /// Empreinte du contenu d'un support : noms et tailles des entrées de la racine, et
    /// occupation du volume (`Volume::allocation`). Zéro s'il est absent. Elle dit si la
    /// médiathèque est encore juste. Parcourir tous les dossiers prenait plusieurs secondes
    /// sur une carte de 10 Go à chaque démarrage ; en échange, un fichier simplement renommé
    /// hors de la racine ne se voit plus.
    pub fn signature(&mut self, drive: Drive) -> u32 {
        let Some(volume) = self.volume(drive) else { return 0 };
        let mut hash = FNV_START;
        let mut mix = |word: u32| hash = (hash ^ word).wrapping_mul(FNV_PRIME);
        let mut start = 0;
        loop {
            let mut batch = [Entry::EMPTY; ENTRIES_PER_READ];
            let mut found = 0;
            let next = volume.list_from(volume.root(), start, |entry| {
                batch[found] = entry;
                found += 1;
                found < ENTRIES_PER_READ
            });
            for entry in &batch[..found] {
                entry.name().iter().for_each(|c| mix(*c as u32));
                mix(entry.size);
            }
            match next {
                Some(position) => start = position,
                None => break,
            }
        }
        volume.allocation(&mut |bytes| bytes.chunks_exact(4).for_each(|w| mix(u32::from_le_bytes([w[0], w[1], w[2], w[3]]))));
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
                    self.card_failed = false;
                } else if self.card.is_none() && !self.card_failed {
                    clock::delay_ms(CARD_SETTLE_MS);
                    self.card = open_card();
                    self.card_failed = self.card.is_none();
                }
                self.card.as_mut()
            }
        }
    }
}
