//! Chargement d'un décodeur d'origine dans la RAM du cœur 1.
//!
//! `tools/pack_firmware.py` copie les modules du firmware officiel dans notre
//! image : un secteur d'annuaire, puis le code et les données de chaque décodeur.
use echo_sdk::core1;
use echo_sdk::mmc::{Host, EMMC, SECTOR};

const FIRMWARE_LBA: u32 = 0x2000;
const DIRECTORY_OFFSET: u32 = 0x20_0000;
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
    unsafe { core::ptr::write_bytes(core1::CODE as *mut u8, 0, core1::RAM_BYTES) };
    if code_len == 0 || !copy(&host, code_at, code_len, core1::CODE) || !copy(&host, data_at, data_len, core1::DATA) {
        return false;
    }
    unsafe { core::ptr::copy_nonoverlapping(CLOCK_TABLE.as_ptr(), core1::DATA as *mut u32, CLOCK_TABLE.len()) };
    true
}
