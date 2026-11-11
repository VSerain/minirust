//! Chien de garde (DesignWare WDT, `0x40120000`) : s'il n'est pas relancé à temps, il
//! redémarre la puce.
//!
//! Le SDK ne l'active jamais. Mais le firmware d'origine le relance dès 1,5 s alors qu'il
//! ne l'active lui-même qu'à 5,1 s : il est possible que le chargeur l'ait déjà armé. On le
//! relance donc à chaque tic d'horloge, ce qui est sans effet s'il est éteint et évite un
//! redémarrage en boucle s'il ne l'est pas.
use crate::reg;

const BASE: u32 = 0x4012_0000;
/// Registre de relance : seule la valeur `RESTART` est prise en compte.
const CRR: u32 = BASE + 0x0C;
const RESTART: u32 = 0x76;

/// Repousse l'échéance du chien de garde.
pub fn feed() {
    reg::write(CRR, RESTART);
}
