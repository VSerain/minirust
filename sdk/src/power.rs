//! Alimentation.
//!
//! Le lecteur ne reste allumé que tant que le firmware maintient GPIO2.6 à 1.
//! Le mettre à 0 coupe le courant : c'est ainsi qu'on s'éteint.
use crate::gpio::Pin;

const HOLD: Pin = Pin::new(2, 6);

/// Garde le lecteur allumé une fois le bouton marche relâché. À appeler tout de suite au démarrage.
pub fn hold() {
    HOLD.output(true);
}

/// Coupe l'alimentation. Sur batterie, cette fonction ne revient jamais.
pub fn off() -> ! {
    HOLD.set(false);
    loop {
        core::hint::spin_loop();
    }
}
