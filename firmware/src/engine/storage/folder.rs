//! Contenu du dossier ouvert dans l'explorateur.
//!
//! On ne garde en mémoire que de quoi trier et retrouver chaque élément : sa position
//! dans le dossier et le début de son nom. Le reste est relu sur le disque à la demande,
//! ce qui permet des dossiers de plusieurs milliers de fichiers.
//!
//! Comme sur le firmware d'origine : sous-dossiers d'abord, puis les fichiers, dans
//! l'ordre des codes de caractères (les majuscules avant les minuscules). Seuls les
//! fichiers audio et les listes de lecture sont montrés.
//!
//! Le chargement se fait par petites étapes (`step`), pour que la musique en cours
//! continue pendant la lecture d'un gros dossier.
use super::fat::{Entry, Volume};
use crate::engine::codecs::format::Format;
use core::cmp::Ordering;

/// Au-delà, les éléments suivants du dossier ne sont pas affichés.
pub const MAX_ITEMS: usize = 2048;
/// Début du nom gardé pour trier : 19 octets, pour qu'un élément tienne en 24 octets.
const KEY_CHARS: usize = 19;
const ENTRIES_PER_STEP: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Audio,
    Directory,
    Playlist,
}

#[derive(Clone, Copy)]
struct Item {
    offset: u32,
    kind: Kind,
    key: [u8; KEY_CHARS],
}

impl Item {
    const EMPTY: Item = Item { offset: 0, kind: Kind::Audio, key: [0; KEY_CHARS] };
}

const _: () = assert!(core::mem::size_of::<Item>() == 24);
static mut ITEMS: [Item; MAX_ITEMS] = [Item::EMPTY; MAX_ITEMS];
/// Ordre d'affichage : des numéros dans `ITEMS`. Déplacer ces numéros coûte bien moins
/// cher que déplacer les éléments à chaque insertion.
static mut ORDER: [u16; MAX_ITEMS] = [0; MAX_ITEMS];

fn items() -> &'static mut [Item; MAX_ITEMS] {
    unsafe { &mut *core::ptr::addr_of_mut!(ITEMS) }
}

/// Prête la mémoire des éléments, 48 Ko, à un écran qui n'a pas de dossier ouvert pendant
/// ce temps : tout `Folder` ouvert devient faux et doit être rechargé ensuite.
pub fn borrow_memory() -> (*mut u8, usize) {
    (items().as_mut_ptr() as *mut u8, core::mem::size_of::<[Item; MAX_ITEMS]>())
}

fn order() -> &'static mut [u16; MAX_ITEMS] {
    unsafe { &mut *core::ptr::addr_of_mut!(ORDER) }
}

fn kind_of(entry: &Entry) -> Option<Kind> {
    if entry.directory {
        Some(Kind::Directory)
    } else if Format::of(entry).is_some() {
        Some(Kind::Audio)
    } else if entry.has_extension(b".m3u") || entry.has_extension(b".m3u8") {
        Some(Kind::Playlist)
    } else {
        None
    }
}

/// Début du nom, un octet par caractère. Un caractère au-delà de 0xFE devient 0xFF et
/// arrête la clé : l'ordre des clés reste celui des noms, et deux clés égales font relire
/// les noms entiers sur le disque.
fn key_of(name: &[u16]) -> [u8; KEY_CHARS] {
    let mut key = [0; KEY_CHARS];
    for (slot, c) in key.iter_mut().zip(name) {
        if *c >= 0xFF {
            *slot = 0xFF;
            break;
        }
        *slot = *c as u8;
    }
    key
}

fn item_of(entry: &Entry, kind: Kind) -> Item {
    Item { offset: entry.offset, kind, key: key_of(entry.name()) }
}

pub struct Folder {
    cluster: u32,
    count: usize,
    /// Où reprendre la lecture du dossier ; `None` quand elle est finie.
    next: Option<u32>,
}

impl Folder {
    /// Prépare le chargement d'un dossier : appeler `step` jusqu'à ce qu'il renvoie vrai.
    pub fn open(cluster: u32) -> Folder {
        Folder { cluster, count: 0, next: Some(0) }
    }

    /// Compare deux éléments. Si les débuts de noms sont égaux, relit le nom sur le disque.
    fn compare(&self, volume: &mut Volume, item: &Item, entry: &Entry, other: &Item) -> Ordering {
        let directory = |i: &Item| i.kind != Kind::Directory;
        let by_key = directory(item).cmp(&directory(other)).then(item.key.cmp(&other.key));
        if by_key != Ordering::Equal {
            return by_key;
        }
        match volume.entry_at(self.cluster, other.offset) {
            Some(stored) => entry.name().cmp(stored.name()),
            None => Ordering::Greater,
        }
    }

    fn insert(&mut self, volume: &mut Volume, entry: &Entry, kind: Kind) {
        if self.count == MAX_ITEMS {
            return;
        }
        let item = item_of(entry, kind);
        let (mut low, mut high) = (0, self.count);
        while low < high {
            let middle = (low + high) / 2;
            let other = items()[order()[middle] as usize];
            if self.compare(volume, &item, entry, &other) == Ordering::Less {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        items()[self.count] = item;
        order().copy_within(low..self.count, low + 1);
        order()[low] = self.count as u16;
        self.count += 1;
    }

    /// Lit quelques entrées de plus. Renvoie vrai quand le dossier est entièrement chargé.
    pub fn step(&mut self, volume: &mut Volume) -> bool {
        let Some(start) = self.next else { return true };
        let mut batch = [Entry::EMPTY; ENTRIES_PER_STEP];
        let mut count = 0;
        self.next = volume.list_from(self.cluster, start, |entry| {
            batch[count] = entry;
            count += 1;
            count < ENTRIES_PER_STEP
        });
        for entry in &batch[..count] {
            if let Some(kind) = kind_of(entry) {
                self.insert(volume, entry, kind);
            }
        }
        self.next.is_none()
    }

    pub fn cluster(&self) -> u32 {
        self.cluster
    }

    pub fn len(&self) -> usize {
        self.count
    }

    fn item(&self, index: usize) -> Option<&'static Item> {
        (index < self.count).then(|| &items()[order()[index] as usize])
    }

    pub fn kind(&self, index: usize) -> Option<Kind> {
        self.item(index).map(|item| item.kind)
    }

    /// Relit un élément sur le disque.
    pub fn get(&self, volume: &mut Volume, index: usize) -> Option<Entry> {
        volume.entry_at(self.cluster, self.item(index)?.offset)
    }

    /// Positions des fichiers audio, dans l'ordre d'affichage.
    pub fn audio_offsets(&self) -> impl Iterator<Item = u32> + '_ {
        (0..self.count).filter_map(|i| self.item(i)).filter(|i| i.kind == Kind::Audio).map(|i| i.offset)
    }

    /// Rang d'un élément parmi les fichiers audio.
    pub fn audio_rank(&self, index: usize) -> usize {
        (0..index).filter(|i| self.kind(*i) == Some(Kind::Audio)).count()
    }

    /// Numéro d'affichage de l'élément rangé à `offset`.
    pub fn index_of(&self, offset: u32) -> Option<usize> {
        (0..self.count).find(|i| self.item(*i).map_or(false, |item| item.offset == offset))
    }
}
