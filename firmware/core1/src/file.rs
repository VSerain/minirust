//! Octets du fichier, pris dans le tampon que le cœur 0 remplit à l'avance (`core1_api`).
//! Le cœur 0 seul touche au stockage ; ici, on dort s'il n'a encore rien apporté.
use crate::api;

/// Lit au plus `into.len()` octets à la position courante ; rend le nombre lu (0 à la fin).
pub fn read(into: &mut [u8]) -> usize {
    if into.is_empty() {
        return 0;
    }
    let read = api::get(api::W_FILE_READ);
    let available = loop {
        let available = api::get(api::W_FILE_WRITE).wrapping_sub(read);
        if available != 0 {
            break available;
        }
        // Rien de neuf : fin du fichier, ou le cœur 0 n'a pas encore lu.
        if api::get(api::W_FILE_END) != 0 && api::get(api::W_FILE_WRITE) == read {
            return 0;
        }
        crate::sleep_until(|| api::get(api::W_FILE_WRITE) != read || api::get(api::W_FILE_END) != 0);
    };
    api::fence();
    let start = read % api::FILE_BYTES;
    let count = (available as usize).min(into.len()).min((api::FILE_BYTES - start) as usize);
    let source = unsafe { core::slice::from_raw_parts((api::FILE_BASE + start) as *const u8, count) };
    into[..count].copy_from_slice(source);
    api::fence();
    api::set(api::W_FILE_READ, read.wrapping_add(count as u32));
    count
}

/// Remplit `into` en entier, sauf en fin de fichier ; rend le nombre lu.
pub fn read_all(into: &mut [u8]) -> usize {
    let mut done = 0;
    while done < into.len() {
        let count = read(&mut into[done..]);
        if count == 0 {
            break;
        }
        done += count;
    }
    done
}

/// Se place à `position` octets du début : le cœur 0 vide le tampon et reprend là.
pub fn seek(position: u32) {
    let sequence = api::get(api::W_FILE_SEEK_SEQ).wrapping_add(1);
    api::set(api::W_FILE_SEEK_OFFSET, position);
    api::fence();
    api::set(api::W_FILE_SEEK_SEQ, sequence);
    while api::get(api::W_FILE_SEEK_DONE) != sequence {
        crate::sleep_until(|| api::get(api::W_FILE_SEEK_DONE) == sequence);
    }
    api::fence();
}
