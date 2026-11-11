//! Chien de garde (DesignWare WDT, `0x40120000`) : s'il n'est pas relancé à temps, il
//! redémarre la puce.
//!
//! Le SDK ne l'active jamais, et `board::init` coupe son horloge et le tient en reset dès
//! 4 ms, comme l'origine. On le relance quand même à chaque tic d'horloge, comme l'origine
//! dès 1,5 s : sans effet tant qu'il est coupé, une garantie de plus s'il ne l'était pas.
use crate::reg;

const BASE: u32 = 0x4012_0000;
/// Registre de relance : seule la valeur `RESTART` est prise en compte.
const CRR: u32 = BASE + 0x0C;
const RESTART: u32 = 0x76;

/// Repousse l'échéance du chien de garde.
pub fn feed() {
    reg::write(CRR, RESTART);
}
