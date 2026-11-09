//! Accès bruts aux registres.
//!
//! Un périphérique se pilote en lisant et écrivant à des adresses fixes. Ces
//! accès doivent être « volatiles » : sinon le compilateur pourrait les supprimer
//! ou les réordonner, puisqu'il ne sait pas que du matériel réagit derrière.

/// Lit un registre 32 bits.
#[inline(always)]
pub fn read(address: u32) -> u32 {
    unsafe { core::ptr::read_volatile(address as *const u32) }
}

/// Écrit un registre 32 bits.
#[inline(always)]
pub fn write(address: u32, value: u32) {
    unsafe { core::ptr::write_volatile(address as *mut u32, value) }
}

/// Lit un registre, le transforme et le réécrit (pour ne changer que quelques bits).
#[inline(always)]
pub fn modify(address: u32, change: impl FnOnce(u32) -> u32) {
    write(address, change(read(address)));
}
