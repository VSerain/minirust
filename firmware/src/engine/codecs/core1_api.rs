//! Notre échange entre les cœurs (`docs/MOTEURS.md` §11), à la place du protocole des
//! décodeurs d'origine. Ce fichier est compilé par les deux programmes : le cœur 0
//! (`engine/codecs/ours.rs`) et le cœur 1 (`firmware/core1`).
//!
//! Tout passe par une mémoire partagée dans la RAM du cœur 1, que les deux cœurs voient à la
//! même adresse : un en-tête de mots, l'anneau du son et le tampon du fichier. Chaque mot n'est
//! écrit que par un seul cœur, ce qui évite tout verrou. Les compteurs des anneaux sont libres
//! (ils tournent sans borne, l'index vient du reste de la division).
//!
//! - **Son** : le cœur 1 écrit des trames au format de la sortie (deux mots par trame, gauche
//!   puis droite, le son dans les bits du haut), le cœur 0 les reprend.
//! - **Fichier** : le cœur 0 remplit le tampon par grosses lectures, le cœur 1 y puise. Pour
//!   lire ailleurs, le cœur 1 demande un déplacement et attend qu'il soit servi.
//! - **Commandes** : une à la fois, du cœur 0 au cœur 1, numérotées ; le cœur 1 rend le numéro
//!   une fois la commande faite.
#![allow(dead_code)]

/// Début de la mémoire partagée, après le code (128 Ko) et les données (96 Ko) du cœur 1.
pub const BASE: u32 = 0x0103_8000;
pub const MAGIC: u32 = u32::from_le_bytes(*b"EC1A");
pub const VERSION: u32 = 3;
const HEADER_BYTES: u32 = 0x1000;

/// Anneau du son : 64 Ko, 8 192 trames (~0,19 s à 44,1 kHz).
pub const PCM_BASE: u32 = BASE + HEADER_BYTES;
pub const PCM_WORDS: u32 = 16 * 1024;
/// Tampon du fichier : 64 Ko (0,8 s de MP3 à 320 kbit/s), une puissance de deux.
pub const FILE_BASE: u32 = PCM_BASE + PCM_WORDS * 4;
pub const FILE_BYTES: u32 = 64 * 1024;
/// Fin de la RAM du cœur 1.
const RAM_END: u32 = 0x0106_0000;
const _: () = assert!(FILE_BASE + FILE_BYTES <= RAM_END);
const _: () = assert!(FILE_BYTES.is_power_of_two() && PCM_WORDS.is_power_of_two());

// Mots de l'en-tête, avec le cœur qui les écrit.
/// Cœur 1, au démarrage : `MAGIC` et `VERSION`.
pub const W_MAGIC: u32 = 0;
pub const W_VERSION: u32 = 1;
/// Anneau du son : mots écrits (cœur 1), mots repris (cœur 0).
pub const W_PCM_WRITE: u32 = 2;
pub const W_PCM_READ: u32 = 3;
/// Tampon du fichier : octets écrits (cœur 0), octets lus (cœur 1).
pub const W_FILE_WRITE: u32 = 4;
pub const W_FILE_READ: u32 = 5;
/// Cœur 0 : 1 quand la fin du fichier est dans le tampon.
pub const W_FILE_END: u32 = 6;
/// Cœur 1 : demande de déplacement (numéro, position en octets) ; cœur 0 : dernier numéro
/// servi. Servir, c'est vider le tampon (`FILE_WRITE` ramené à `FILE_READ`) et reprendre la
/// lecture à la position demandée.
pub const W_FILE_SEEK_SEQ: u32 = 7;
pub const W_FILE_SEEK_OFFSET: u32 = 8;
pub const W_FILE_SEEK_DONE: u32 = 9;
/// Cœur 0 : commande (arguments, puis code, puis numéro en dernier) ; cœur 1 : dernier numéro
/// fait.
pub const W_COMMAND_SEQ: u32 = 10;
pub const W_COMMAND: u32 = 11;
pub const W_COMMAND_DONE: u32 = 12;
/// Cœur 1 : état du morceau.
pub const W_STATUS: u32 = 13;
pub const W_HERTZ: u32 = 14;
pub const W_BITS: u32 = 15;
/// Débit en bit/s.
pub const W_BITRATE: u32 = 16;
pub const W_DURATION_MS: u32 = 17;
/// Valeur de `PCM_WRITE` où commence le son du dernier `OPEN` ou `SEEK` : le cœur 0 y amène
/// `PCM_READ` quand la commande est faite, pour abandonner l'ancien son.
pub const W_PCM_START: u32 = 18;
/// Cœur 1, mesures (compteurs libres, qui reviennent à zéro) : blocs décodés ; cycles passés à
/// décoder et traiter ; son compteur de cycles, relevé à chaque tour de boucle ; trames de son
/// rendues. Le cœur 0 en tire la charge (`charge`) sans connaître la fréquence du cœur 1.
pub const W_BLOCKS: u32 = 19;
pub const W_WORK_CYCLES: u32 = 20;
pub const W_NOW_CYCLES: u32 = 21;
pub const W_FRAMES: u32 = 22;
/// Cœur 1 : 1 quand il va dormir, faute de travail (`wfi`). Le cœur 0 le réveille alors par
/// la mailbox (`WAKE`) dès qu'il lui donne de quoi faire : commande, octets du fichier,
/// déplacement servi, ou au moins `W_WAKE_WORDS` mots libres dans l'anneau du son. Sans
/// réveil, le cœur 1 se réveille de lui-même à chaque tour de son SysTick (~50 ms).
pub const W_SLEEPING: u32 = 23;
pub const W_WAKE_WORDS: u32 = 24;
/// Cœur 1, mesures : réveils par la mailbox ; par SysTick seul avec du travail en attente (un
/// réveil manqué) ; par SysTick seul sans rien à faire (il se rendort).
pub const W_WAKES_MAILBOX: u32 = 25;
pub const W_WAKES_TICK: u32 = 26;
pub const W_WAKES_IDLE: u32 = 27;
/// Arguments de la commande (cœur 0).
pub const W_ARGS: u32 = 32;
pub const ARGS: u32 = 32;

// Commandes.
/// Ouvre un morceau : format (numéro de décodeur d'origine), taille du fichier. L'état passe
/// à `OPENED` : rien n'est décodé avant `PLAY`, le temps de recevoir l'égaliseur, qui dépend
/// de la fréquence du morceau.
pub const OPEN: u32 = 1;
/// Saute à une position (ms).
pub const SEEK: u32 = 2;
/// Égaliseur : actif, gain, puis 5 filtres de 5 coefficients (`Equalizer::parts`).
pub const EQUALIZER: u32 = 3;
/// Arrête le décodage.
pub const STOP: u32 = 4;
/// Lance le décodage d'un morceau ouvert.
pub const PLAY: u32 = 5;
/// Met le cœur 1 en sommeil, sans plus toucher à la mémoire : à envoyer avant de l'arrêter.
/// Le cœur 1 rend le numéro puis dort ; arrêté en pleine lecture de la mémoire partagée, il
/// bloquait le bus, et le cœur 0 se figeait à sa première écriture dans cette RAM.
pub const PARK: u32 = 6;

/// Réveil du cœur 1 : message sur le canal 0 de la mailbox (seule l'interruption compte).
pub const WAKE_CHANNEL: u32 = 0;
pub const WAKE: u32 = 0x10;

// États.
pub const IDLE: u32 = 0;
pub const PLAYING: u32 = 1;
pub const ENDED: u32 = 2;
pub const FAILED: u32 = 3;
pub const OPENED: u32 = 4;

/// Formats : numéros hérités de ceux des décodeurs d'origine.
pub const FORMAT_MP3: u32 = 0;
pub const FORMAT_WAV: u32 = 3;
pub const FORMAT_FLAC: u32 = 6;

pub fn get(word: u32) -> u32 {
    unsafe { core::ptr::read_volatile((BASE + 4 * word) as *const u32) }
}

pub fn set(word: u32, value: u32) {
    unsafe { core::ptr::write_volatile((BASE + 4 * word) as *mut u32, value) }
}

/// À placer entre l'écriture des données et celle du compteur qui les annonce, et entre la
/// lecture d'un compteur et celle des données.
pub fn fence() {
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
}
