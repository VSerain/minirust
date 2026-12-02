//! Chargement de notre programme du cœur 1 (`firmware/core1`) dans sa RAM.
//!
//! `tools/pack_firmware.py` le range dans notre image : un secteur d'annuaire, puis son code
//! et ses données. L'annuaire garde la forme de celui de l'origine, qui y rangeait un
//! décodeur par numéro.
use minirust_sdk::core1;
use minirust_sdk::mmc::{Host, EMMC, SECTOR};

const FIRMWARE_LBA: u32 = 0x2000;
const DIRECTORY_OFFSET: u32 = 0x19_0000;
const DIRECTORY_LBA: u32 = FIRMWARE_LBA + DIRECTORY_OFFSET / SECTOR as u32;
const MAGIC: &[u8] = b"ECOD";
const HEADER_BYTES: usize = 16;
const ENTRY_BYTES: usize = 16;

/// Notre programme du cœur 1, rangé par `pack_firmware.py` sous ce numéro.
pub const CORE1_PROGRAM: u32 = 11;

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

/// Copie le programme `id` dans la RAM du cœur 1, qui doit être à l'arrêt.
pub fn load(id: u32) -> bool {
    let host = Host { base: EMMC };
    let mut directory = [0u8; SECTOR];
    if host.read(DIRECTORY_LBA, &mut directory).is_err() || !directory.starts_with(MAGIC) {
        return false;
    }
    let entry = &directory[HEADER_BYTES + id as usize * ENTRY_BYTES..];
    let (code_at, code_len, data_at, data_len) = (le32(entry), le32(&entry[4..]), le32(&entry[8..]), le32(&entry[12..]));
    // Le programme suppose ses variables à zéro : il ne doit rien hériter du précédent.
    unsafe { core::ptr::write_bytes(core1::CODE as *mut u8, 0, core1::RAM_BYTES) };
    code_len != 0 && copy(&host, code_at, code_len, core1::CODE) && copy(&host, data_at, data_len, core1::DATA)
}
