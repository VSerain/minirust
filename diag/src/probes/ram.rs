//! Taille réelle de la RAM : on avance bloc par bloc depuis le début d'une zone, en
//! écrivant deux motifs puis en relisant, jusqu'au premier bloc qui ne répond pas.
//!
//! Rien n'est détruit : chaque mot testé est remis à sa valeur, les interruptions coupées.
//! La zone où ce firmware tourne (code et pile) n'est pas touchée : elle compte comme
//! présente, puisqu'on y tourne.
use minirust_sdk::{interrupts, probe};

/// Un mot testé par bloc.
pub const BLOCK_BYTES: u32 = 1024;
const PATTERN: u32 = 0x5AA5_C33C;

/// Où s'arrête le test d'une zone.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Le premier bloc absent a provoqué une faute de bus.
    Fault,
    /// Le premier bloc absent ne garde pas ce qu'on y écrit.
    NoMemory,
    /// L'adresse retombe sur le début de la zone : la mémoire se répète.
    Mirror,
    /// Tout a répondu jusqu'à la limite du test.
    Limit,
}

pub struct Zone {
    pub name: &'static str,
    pub base: u32,
    /// Octets qui répondent depuis `base`.
    pub bytes: u32,
    pub end: End,
}

/// Zones à mesurer, et la limite de chaque test. Celle du cœur 1 s'arrête où commencent
/// ses périphériques (`0x01060000` : accélérateur LPC, puis son DMA) : y écrire un motif
/// pourrait lancer un transfert.
const ZONES: [(&str, u32, u32); 2] = [("SYSTEME", 0x0300_0000, 0x0020_0000), ("COEUR 1", 0x0100_0000, 0x0006_0000)];
/// Code et pile de ce firmware : voir `link.x`.
const OWN_START: u32 = 0x0305_0000;
const OWN_END: u32 = 0x0307_A000;

/// Teste un mot sans le perdre. `base` sert à voir si l'écriture y retombe.
fn test_word(address: u32, base: u32) -> Option<End> {
    interrupts::critical(|| {
        let Some(old) = probe::read(address) else { return Some(End::Fault) };
        let old_base = if address != base { probe::read(base) } else { None };
        let mut result = None;
        for pattern in [PATTERN ^ address, !(PATTERN ^ address)] {
            if !probe::write(address, pattern) {
                result = Some(End::Fault);
                break;
            }
            if probe::read(address) != Some(pattern) {
                result = Some(End::NoMemory);
                break;
            }
            if old_base.is_some() && probe::read(base) == Some(pattern) {
                result = Some(End::Mirror);
                break;
            }
        }
        probe::write(address, old);
        if let Some(value) = old_base {
            probe::write(base, value);
        }
        result
    })
}

fn measure_zone(name: &'static str, base: u32, limit: u32) -> Zone {
    let mut offset = 0;
    while offset < limit {
        let address = base + offset;
        let own = (OWN_START..OWN_END).contains(&address);
        if !own {
            if let Some(end) = test_word(address, base) {
                return Zone { name, base, bytes: offset, end };
            }
        }
        offset += BLOCK_BYTES;
    }
    Zone { name, base, bytes: limit, end: End::Limit }
}

/// Mesure les deux zones de RAM connues.
pub fn measure() -> [Zone; 2] {
    probe::precise_faults();
    // La mise en route coupe l'horloge de la RAM du cœur 1 : sans elle, le vrai lecteur y
    // lisait « 0 KO VIDE ». On l'alimente comme avant d'y copier un décodeur.
    minirust_sdk::core1::hold();
    ZONES.map(|(name, base, limit)| measure_zone(name, base, limit))
}
