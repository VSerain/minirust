//! `malloc` et `free` pour le code C (Helix) : une réserve fixe, distribuée dans l'ordre.
//! Le décodeur n'alloue qu'une fois, à sa création, et le cœur 0 remet toute la RAM à zéro à
//! chaque chargement du programme : rien n'est jamais rendu.
use core::sync::atomic::{AtomicUsize, Ordering};

/// Helix demande ~27 Ko (MP3DecInfo, tampons de Huffman, IMDCT, banc de filtres).
const ARENA_BYTES: usize = 40 * 1024;
const ALIGN: usize = 8;

#[repr(align(8))]
struct Arena([u8; ARENA_BYTES]);

static mut ARENA: Arena = Arena([0; ARENA_BYTES]);
static USED: AtomicUsize = AtomicUsize::new(0);

#[no_mangle]
pub extern "C" fn malloc(size: usize) -> *mut u8 {
    let size = (size + ALIGN - 1) & !(ALIGN - 1);
    let start = USED.load(Ordering::Relaxed);
    if start + size > ARENA_BYTES {
        return core::ptr::null_mut();
    }
    USED.store(start + size, Ordering::Relaxed);
    unsafe { core::ptr::addr_of_mut!(ARENA.0).cast::<u8>().add(start) }
}

#[no_mangle]
pub extern "C" fn free(_: *mut u8) {}
