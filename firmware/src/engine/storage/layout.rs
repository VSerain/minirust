//! Disposition de la mémoire interne, lue dans l'IDB comme le fait le firmware d'origine.
//!
//! L'IDB (secteur `0x40`, recopié tous les `0x400` secteurs) donne la taille de la zone
//! système en Mo, à `+0x202`. L'origine en déduit tout le reste, relevé dans l'émulateur en
//! faisant varier cette taille : ses réglages (`SAVE`) juste après la zone système, en
//! `0x2000 + taille × 0x800`, puis le MBR du volume utilisateur `0x64000` secteurs plus loin.
//!
//! Nos propres données (réglages et médiathèque, `settings` et `library::database`) vont à
//! la fin de la zone d'index de l'origine : elle suit `SAVE` sur `0x64000` secteurs, dont
//! l'origine n'utilise que les `0x54408` premiers (relevé avec une zone système de 128 Mo).
//! Cette place existe quel que soit le modèle, alors que la zone système n'en laisse pas : le
//! vrai 512 Mo a une zone système de 68 Mo, presque remplie par les deux emplacements du
//! firmware. Sans IDB lisible, on ne lit ni n'écrit nos données, plutôt que d'écraser quoi que
//! ce soit au hasard. En revenant au firmware d'origine, son index peut être à refaire.
use minirust_sdk::mmc::{Host, EMMC, SECTOR};
use core::sync::atomic::{AtomicU32, Ordering};

const IDB_LBA: u32 = 0x40;
const IDB_COPIES: u32 = 5;
const IDB_SPACING: u32 = 0x400;
const IDB_MAGIC: u32 = 0xFCDC_8C3B;
/// Dans l'IDB, après son premier secteur : taille de la zone système, en Mo.
const SYSTEM_MIB_AT: usize = 0x202;
const IDB_SECTORS: usize = 2;
const FIRMWARE_LBA: u32 = 0x2000;
const SECTORS_PER_MIB: u32 = 0x800;
/// Du bloc `SAVE` de l'origine au MBR du volume utilisateur.
const SAVE_TO_MBR: u32 = 0x64000;
/// Zone système supposée sans IDB lisible : celle de l'émulateur et du 8 Go.
const KNOWN_SYSTEM_MIB: u32 = 128;
/// Début de nos données, après `SAVE` : au-delà de l'index de l'origine (`0x54408`).
const PRIVATE_FROM_SAVE: u32 = 0x5_8000;
/// Place réservée à nos données : elles s'arrêtent bien avant le MBR (`0x64000`).
pub const PRIVATE_SECTORS: u32 = 0x2000;
const _: () = assert!(PRIVATE_FROM_SAVE + PRIVATE_SECTORS <= SAVE_TO_MBR);

/// Taille de la zone système lue dans l'IDB ; 0 tant qu'elle n'est pas connue.
static SYSTEM_MIB: AtomicU32 = AtomicU32::new(0);

/// Lit l'IDB (une copie après l'autre) et retient la taille de la zone système. Rend
/// `None` si aucune copie n'est lisible.
pub fn read() -> Option<u32> {
    let host = Host { base: EMMC };
    let mut idb = [[0u8; SECTOR]; IDB_SECTORS];
    for copy in 0..IDB_COPIES {
        let lba = IDB_LBA + copy * IDB_SPACING;
        let [first, second] = &mut idb;
        if host.read(lba, first).is_err() || host.read(lba + 1, second).is_err() {
            continue;
        }
        if u32::from_le_bytes([first[0], first[1], first[2], first[3]]) != IDB_MAGIC {
            continue;
        }
        let at = SYSTEM_MIB_AT - SECTOR;
        let mib = u16::from_le_bytes([second[at], second[at + 1]]) as u32;
        if mib != 0 {
            SYSTEM_MIB.store(mib, Ordering::Relaxed);
            return Some(mib);
        }
    }
    None
}

/// Secteurs de nos données réservés aux essais d'écriture (console `ecritest`) : après la
/// médiathèque, qui s'arrête à `0x1D51`.
#[cfg_attr(not(feature = "etapes"), allow(dead_code))]
pub const TEST_FIRST: u32 = 0x1F00;
#[cfg_attr(not(feature = "etapes"), allow(dead_code))]
pub const TEST_SECTORS: u32 = 0x40;
const _: () = assert!(TEST_FIRST + TEST_SECTORS <= PRIVATE_SECTORS);

/// Taille de la zone système, si l'IDB a été lu.
pub fn system_mib() -> Option<u32> {
    Some(SYSTEM_MIB.load(Ordering::Relaxed)).filter(|mib| *mib != 0)
}

fn save() -> u32 {
    FIRMWARE_LBA + system_mib().unwrap_or(KNOWN_SYSTEM_MIB) * SECTORS_PER_MIB
}

/// MBR du volume utilisateur : calculé comme l'origine, ou la valeur connue sans IDB.
pub fn mbr() -> u32 {
    save() + SAVE_TO_MBR
}

/// Premier secteur de nos données.
pub fn private_base() -> u32 {
    save() + PRIVATE_FROM_SAVE
}

/// Vrai si l'on sait où sont nos données : l'IDB a été lu.
pub fn private_ok() -> bool {
    system_mib().is_some()
}

/// Lit le secteur `offset` de nos données ; refusé sans IDB.
pub fn read_private(offset: u32, out: &mut [u8; SECTOR]) -> Result<(), ()> {
    if !private_ok() || offset >= PRIVATE_SECTORS {
        return Err(());
    }
    Host { base: EMMC }.read(private_base() + offset, out).map_err(|_| ())
}

/// Écrit le secteur `offset` de nos données ; refusé sans IDB.
pub fn write_private(offset: u32, data: &[u8; SECTOR]) -> Result<(), ()> {
    if !private_ok() || offset >= PRIVATE_SECTORS {
        return Err(());
    }
    Host { base: EMMC }.write(private_base() + offset, data).map_err(|_| ())
}
