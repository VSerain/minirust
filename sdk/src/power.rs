//! Alimentation.
//!
//! Le lecteur ne reste allumé que tant que le firmware maintient GPIO2.6 à 1.
//! Le mettre à 0 coupe le courant : c'est ainsi qu'on s'éteint.
use crate::gpio::Pin;

const HOLD: Pin = Pin::new(2, 6);
/// Bouton marche, sur sa propre broche (voir `keys`).
const POWER_KEY: Pin = Pin::new(2, 5);

/// Garde le lecteur allumé une fois le bouton marche relâché. À appeler tout de suite au démarrage.
pub fn hold() {
    HOLD.output(true);
}

/// GRF : fonction des broches GPIO2.0 à 2.7, puis GPIO0.8 à 0.15 (deux bits par broche,
/// écriture masquée). Ces valeurs mettent GPIO2.6, puis GPIO0.14, en simple GPIO.
const GRF_GPIO2A_MUX: u32 = 0x5001_0040;
const HOLD_AS_GPIO: u32 = 0x3000_0000;
const GRF_GPIO0B_MUX: u32 = 0x5001_0004;
const SECOND_HOLD_AS_GPIO: u32 = 0x3000_0000;
/// GPIO0.14 : l'origine la met à 0 juste avant GPIO2.6 pour s'éteindre. Rôle exact inconnu,
/// sans doute une autre commande de l'alimentation.
const SECOND_HOLD: Pin = Pin::new(0, 14);

/// Laisse au courant le temps de tomber après `HOLD` à 0.
const FALL_MS: u32 = 500;
/// Appui sur Power qui rallume un lecteur resté alimenté.
const WAKE_PRESS_MS: u32 = 1000;
/// `AIRCR` : clé d'écriture et SYSRESETREQ, redémarrage de la puce.
const AIRCR: u32 = 0xE000_ED0C;
const SYSTEM_RESET: u32 = 0x05FA_0004;

/// Coupe l'alimentation. Ne revient jamais.
///
/// Sur batterie, le courant tombe. Câble USB branché, il reste : sur le vrai lecteur, le
/// firmware restait alors figé sur l'écran d'au revoir, sourd à toutes les touches. Comme
/// l'origine dans ce cas, on éteint le rétroéclairage et on attend ; un appui long sur Power
/// redémarre le lecteur. Débrancher le câble l'éteint pour de bon, `HOLD` étant déjà à 0.
pub fn off() -> ! {
    // Séquence de l'origine juste avant de couper (relevée sur MINIV400, sur batterie) :
    // GPIO2.6 et GPIO0.14 repassent en GPIO, GPIO0.14 descend, puis GPIO2.6. Sur le vrai
    // lecteur, GPIO2.6 seule ne coupait pas le courant : l'écran d'au revoir restait affiché.
    crate::reg::write(GRF_GPIO2A_MUX, HOLD_AS_GPIO);
    crate::reg::write(GRF_GPIO0B_MUX, SECOND_HOLD_AS_GPIO);
    SECOND_HOLD.output(false);
    HOLD.set(false);
    crate::clock::delay_ms(FALL_MS);
    crate::backlight::off();
    while POWER_KEY.is_high() {
        crate::interrupts::sleep();
    }
    loop {
        crate::interrupts::sleep();
        let start = crate::clock::now_ms();
        while POWER_KEY.is_high() {
            if crate::clock::now_ms().wrapping_sub(start) >= WAKE_PRESS_MS {
                HOLD.set(true);
                crate::reg::write(AIRCR, SYSTEM_RESET);
                loop {
                    core::hint::spin_loop();
                }
            }
        }
    }
}
