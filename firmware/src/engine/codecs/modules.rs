//! Chargement d'un décodeur d'origine dans la RAM du cœur 1.
//!
//! `tools/pack_firmware.py` copie les modules du firmware officiel dans notre
//! image : un secteur d'annuaire, puis le code et les données de chaque décodeur.
use super::format::Format;
use crate::engine::trace;
use echo_sdk::core1;
use echo_sdk::mmc::{Host, EMMC, SECTOR};

const FIRMWARE_LBA: u32 = 0x2000;
const DIRECTORY_OFFSET: u32 = 0x19_0000;
const DIRECTORY_LBA: u32 = FIRMWARE_LBA + DIRECTORY_OFFSET / SECTOR as u32;
const MAGIC: &[u8] = b"ECOD";
const HEADER_BYTES: usize = 16;
const ENTRY_BYTES: usize = 16;

/// Fréquences du système, en Hz, posées au début des données du décodeur.
/// Il s'en sert pour ses temporisations : à zéro, il attendrait presque indéfiniment.
/// Valeurs relevées dans le firmware d'origine pendant une lecture.
const CLOCK_TABLE: [u32; 34] = {
    let mut table = [0; 34];
    table[0] = 144_000_000;
    table[2] = 144_000_000;
    table[4] = 144_000_000;
    table[5] = 144_000_000;
    table[6] = 144_000_000;
    table[7] = 144_000_000;
    table[8] = 48_000_000;
    table[9] = 48_000_000;
    table[10] = 48_000_000;
    table[11] = 72_000_000;
    table[12] = 144_000_000;
    table[13] = 144_000_000;
    table[14] = 144_000_000;
    table[27] = 1_000_000;
    table[33] = 24_000_000;
    table
};

fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// Version `etapes` : relit le premier secteur du décodeur et le compare à la RAM du cœur 1,
/// pour savoir si la copie y arrive vraiment sur le vrai lecteur.
fn check_copy(host: &Host, offset: u32) {
    let mut sector = [0u8; SECTOR];
    if host.read(DIRECTORY_LBA + offset / SECTOR as u32, &mut sector).is_err() {
        trace::step("RELECTURE DU DECODEUR IMPOSSIBLE");
        return;
    }
    let skip = (offset % SECTOR as u32) as usize;
    let stored = |i: usize| u32::from_le_bytes([sector[skip + i], sector[skip + i + 1], sector[skip + i + 2], sector[skip + i + 3]]);
    let in_ram = |i: usize| unsafe { core::ptr::read_volatile((core1::CODE as usize + i) as *const u32) };
    let wrong = (0..(SECTOR - skip) / 4).filter(|w| stored(w * 4) != in_ram(w * 4)).count() as u32;
    COPY_ERRORS.store(wrong, core::sync::atomic::Ordering::Relaxed);
    trace::status("COPIE: ECARTS PILE ENTREE", &[wrong, in_ram(0), in_ram(4)]);
}

/// Mots faux dans le premier secteur copié, relevé par `check_copy` (version `etapes`).
static COPY_ERRORS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

pub fn copy_errors() -> u32 {
    COPY_ERRORS.load(core::sync::atomic::Ordering::Relaxed)
}

fn copy(host: &Host, offset: u32, length: u32, target: u32) -> bool {
    let mut sector = [0u8; SECTOR];
    let first = DIRECTORY_LBA + offset / SECTOR as u32;
    let mut done = 0;
    while done < length {
        if host.read(first + done / SECTOR as u32, &mut sector).is_err() {
            return false;
        }
        let count = (length - done).min(SECTOR as u32);
        unsafe { core::ptr::copy_nonoverlapping(sector.as_ptr(), (target + done) as *mut u8, count as usize) };
        done += count;
    }
    true
}

/// Notre programme du cœur 1 (`firmware/core1`), rangé par `pack_firmware.py` sous ce numéro.
pub const CORE1_PROGRAM: u32 = 11;

/// Formats confiés à notre programme du cœur 1 plutôt qu'au décodeur d'origine (un bit par
/// numéro d'origine). Version `etapes` : commande `coeur1`, le temps de le valider.
/// Les fonctions `coeur1_wav` et `coeur1_mp3` (essais dans l'émulateur, sans console) partent
/// avec ce format confié.
static OURS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(
    if cfg!(feature = "coeur1_wav") { 1 << 3 } else { 0 } | if cfg!(feature = "coeur1_mp3") { 1 << 0 } else { 0 },
);

#[cfg_attr(not(feature = "etapes"), allow(dead_code))]
pub fn set_ours(format: Format, ours: bool) {
    let bit = 1 << format.stock_id();
    if ours {
        OURS.fetch_or(bit, core::sync::atomic::Ordering::Relaxed);
    } else {
        OURS.fetch_and(!bit, core::sync::atomic::Ordering::Relaxed);
    }
}

/// Vrai si `format` passe par notre programme du cœur 1.
pub fn is_ours(format: Format) -> bool {
    OURS.load(core::sync::atomic::Ordering::Relaxed) & 1 << format.stock_id() != 0
}

/// Copie le décodeur `id` dans la RAM du cœur 1, qui doit être à l'arrêt.
pub fn load(id: u32) -> bool {
    let host = Host { base: EMMC };
    let mut directory = [0u8; SECTOR];
    if host.read(DIRECTORY_LBA, &mut directory).is_err() || !directory.starts_with(MAGIC) {
        return false;
    }
    let entry = &directory[HEADER_BYTES + id as usize * ENTRY_BYTES..];
    let (code_at, code_len, data_at, data_len) = (le32(entry), le32(&entry[4..]), le32(&entry[8..]), le32(&entry[12..]));
    // Le décodeur suppose ses variables à zéro : il ne doit rien hériter du précédent.
    // Sauf la boîte noire, en fin de RAM.
    unsafe { core::ptr::write_bytes(core1::CODE as *mut u8, 0, (super::core1_api::BLACK_BOX - core1::CODE) as usize) };
    if code_len == 0 || !copy(&host, code_at, code_len, core1::CODE) || !copy(&host, data_at, data_len, core1::DATA) {
        return false;
    }
    if trace::enabled() {
        check_copy(&host, code_at);
    }
    unsafe { core::ptr::copy_nonoverlapping(CLOCK_TABLE.as_ptr(), core1::DATA as *mut u32, CLOCK_TABLE.len()) };
    true
}
