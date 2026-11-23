//! Prise USB : présence du câble, stockage de masse (`storage`), et port série USB (CDC ACM)
//! pour le diagnostic.
//!
//! Le contrôleur est un Synopsys DWC2 en mode périphérique, à `0x60080000`. On s'en sert sans
//! son DMA ni ses interruptions : `poll`, appelé souvent, traite ce qui est arrivé et envoie
//! ce qui attend. Sous Linux, le lecteur apparaît comme `/dev/ttyACM0` (pilote standard).
//!
//! Mise en route relevée sur le firmware d'origine (émulateur, câble branché) : horloges,
//! resets, PHY dans le GRF, puis le cœur du contrôleur. Points 1 IN et 1 OUT en bulk 512
//! octets comme l'origine (dont les FIFO par défaut suffisent), point 2 IN pour la ligne
//! série, jamais utilisé.
//!
//! Deux présentations, jamais ensemble : le contrôleur n'a que deux points IN en plus du point
//! 0 (`GHWCFG4` du vrai lecteur : `0x09E04061`), et le port série les prend. Port série pour le
//! diagnostic (version `etapes`), ou stockage de masse sur le point 1 comme l'origine.
//! Essayé ensemble (stockage sur le point 3) : le PC n'en recevait jamais de réponse.
pub mod storage;

use crate::{clock, reg};

const STATUS: u32 = 0x5001_00E8;
const VBUS: u32 = 1 << 1;

/// Vrai quand le connecteur reçoit du 5 V.
pub fn cable() -> bool {
    reg::read(STATUS) & VBUS != 0
}

// ---- Mise en route : CRU et GRF, comme l'origine ----

const CRU_GATES: u32 = 0x4018_0080;
const CRU_RESETS: u32 = 0x4018_00C0;
/// Portes d'horloge : le mot de 16 bits du haut choisit les bits écrits, 0 ouvre l'horloge.
const GATE_OPEN: [(u32, u32); 2] = [(CRU_GATES, 1 << (16 + 7)), (CRU_GATES + 0x18, 1 << (16 + 10))];
/// Resets du contrôleur et du PHY, relâchés dans cet ordre.
const RESET_ORDER: [u32; 3] = [1, 2, 0];
const PHY_SETUP: [(u32, u32); 4] = [(0x5001_00B8, 0x0001_0000), (0x5001_00B4, 0x000E_0002), (0x5001_0098, 0x0004_0004), (0x5001_00B4, 0x0001_0000)];
const PHY_TUNING: [(u32, u32); 4] = [(0x5001_0088, 0x0C00_0C00), (0x5001_0084, 0xE01F_0003), (0x5001_008C, 0x001C_0014), (0x5001_0080, 0x0007_0004)];
const GATE_SETTLE_US: u32 = 5;
const RESET_SETTLE_MS: u32 = 5;
const PHY_SETTLE_MS: u32 = 200;
const CORE_RESET_LIMIT: u32 = 100_000;

// ---- Contrôleur ----

const BASE: u32 = 0x6008_0000;
const GOTGINT: u32 = BASE + 0x004;
const GAHBCFG: u32 = BASE + 0x008;
const GRSTCTL: u32 = BASE + 0x010;
const GINTSTS: u32 = BASE + 0x014;
const GINTMSK: u32 = BASE + 0x018;
const GRXSTSP: u32 = BASE + 0x020;
/// Place libre dans la FIFO d'émission partagée, en mots (bits 15:0).
const GNPTXSTS: u32 = BASE + 0x02C;
const DCFG: u32 = BASE + 0x800;
const DCTL: u32 = BASE + 0x804;
const DIEPMSK: u32 = BASE + 0x810;
const DOEPMSK: u32 = BASE + 0x814;
const DAINTMSK: u32 = BASE + 0x81C;
const PCGCCTL: u32 = BASE + 0xE00;
const FIFO: u32 = BASE + 0x1000;
const FIFO_STRIDE: u32 = 0x1000;

const fn diepctl(n: u32) -> u32 {
    BASE + 0x900 + 0x20 * n
}
const fn diepint(n: u32) -> u32 {
    BASE + 0x908 + 0x20 * n
}
const fn dieptsiz(n: u32) -> u32 {
    BASE + 0x910 + 0x20 * n
}
const fn doepctl(n: u32) -> u32 {
    BASE + 0xB00 + 0x20 * n
}
const fn doepint(n: u32) -> u32 {
    BASE + 0xB08 + 0x20 * n
}
const fn doeptsiz(n: u32) -> u32 {
    BASE + 0xB10 + 0x20 * n
}

const CORE_SOFT_RESET: u32 = 1 << 0;
const AHB_IDLE: u32 = 1 << 31;
/// Vidage des FIFO : toutes les FIFO d'émission (numéro 0x10), puis celle de réception.
const FLUSH_ALL_TX: u32 = 0x10 << 6 | 1 << 5;
const FLUSH_RX: u32 = 1 << 4;
const SOFT_DISCONNECT: u32 = 1 << 1;
/// `DCTL` : poser puis lever le NAK global, en entrée (IN) et en sortie (OUT).
const SET_IN_NAK: u32 = 1 << 7;
const CLEAR_IN_NAK: u32 = 1 << 8;
const SET_OUT_NAK: u32 = 1 << 9;
const CLEAR_OUT_NAK: u32 = 1 << 10;
/// `GINTSTS` : le NAK global est en place.
const IN_NAK_EFFECTIVE: u32 = 1 << 6;
const OUT_NAK_EFFECTIVE: u32 = 1 << 7;
const NAK_WAIT_LIMIT: u32 = 100_000;
/// GAHBCFG : seuil « FIFO d'émission vide » à vide complet, comme l'origine.
const AHB_CONFIG: u32 = 0x80;
const RXFLVL: u32 = 1 << 4;
const USBRST: u32 = 1 << 12;
const ENUMDNE: u32 = 1 << 13;
const EPENA: u32 = 1 << 31;
const SNAK: u32 = 1 << 27;
/// `DIEPCTL` : arrêter le point ; `DIEPINT` : il est arrêté.
const EPDIS: u32 = 1 << 30;
const EP_DISABLED: u32 = 1 << 1;
const CNAK: u32 = 1 << 26;
const SETD0PID: u32 = 1 << 28;
const STALL: u32 = 1 << 21;
const USB_ACTIVE: u32 = 1 << 15;
const PACKET_SHIFT: u32 = 19;
const SETUP_COUNT: u32 = 3 << 29;
const ADDRESS_SHIFT: u32 = 4;
const ADDRESS_MASK: u32 = 0x7F << ADDRESS_SHIFT;
/// Statut de réception : point, octets, genre de paquet.
const OUT_DATA: u32 = 2;
const SETUP_COMPLETE: u32 = 4;
const SETUP_DATA: u32 = 6;
const BULK: u32 = 2;
const INTERRUPT: u32 = 3;
const TYPE_SHIFT: u32 = 18;

const EP0_SIZE: usize = 64;
const BULK_SIZE: usize = 512;
const DATA_EP: u32 = 1;
const NOTIFY_EP: u32 = 2;
const NOTIFY_SIZE: u32 = 8;

// ---- Descripteurs ----

/// Identifiant de test de pid.codes (logiciel libre, usage privé).
const fn device(class: [u8; 3]) -> [u8; 18] {
    [18, 1, 0x00, 0x02, class[0], class[1], class[2], EP0_SIZE as u8, 0x09, 0x12, 0x01, 0x00, 0x00, 0x01, 1, 2, 3, 1]
}
/// Port série : classe communication. Stockage : la classe est dans l'interface.
const DEVICE_SERIAL: [u8; 18] = device([0x02, 0, 0]);
const DEVICE_STORAGE: [u8; 18] = device([0, 0, 0]);

/// Interfaces 0 et 1 du port série (CDC ACM).
const SERIAL_INTERFACES: [u8; 58] = [
    9, 4, 0, 0, 1, 0x02, 0x02, 0x01, 0, // interface 0 : communication, ACM, AT
    5, 0x24, 0x00, 0x10, 0x01, // en-tête CDC 1.10
    5, 0x24, 0x01, 0x00, 1, // gestion d'appel
    4, 0x24, 0x02, 0x02, // ACM : ligne série
    5, 0x24, 0x06, 0, 1, // union : 0 commande 1
    7, 5, 0x80 | NOTIFY_EP as u8, INTERRUPT as u8, NOTIFY_SIZE as u8, 0, 16, // notifications
    9, 4, 1, 0, 2, 0x0A, 0, 0, 0, // interface 1 : données
    7, 5, DATA_EP as u8, BULK as u8, 0x00, 0x02, 0, // bulk OUT 512
    7, 5, 0x80 | DATA_EP as u8, BULK as u8, 0x00, 0x02, 0, // bulk IN 512
];
/// Interface de stockage de masse : SCSI, Bulk-Only, points bulk 512 octets.
const fn storage_interface(number: u8) -> [u8; 23] {
    let ep = storage::EP as u8;
    [9, 4, number, 0, 2, 0x08, 0x06, 0x50, 0, 7, 5, ep, BULK as u8, 0x00, 0x02, 0, 7, 5, 0x80 | ep, BULK as u8, 0x00, 0x02, 0]
}

/// En-tête de configuration (500 mA) suivi de morceaux de descripteurs.
const fn configuration<const N: usize>(interfaces: u8, parts: [&[u8]; 3]) -> [u8; N] {
    let mut out = [0u8; N];
    let header = [9, 2, N as u8, (N >> 8) as u8, interfaces, 1, 0, 0x80, 250];
    let mut at = 0;
    while at < 9 {
        out[at] = header[at];
        at += 1;
    }
    let mut part = 0;
    while part < parts.len() {
        let mut i = 0;
        while i < parts[part].len() {
            out[at] = parts[part][i];
            at += 1;
            i += 1;
        }
        part += 1;
    }
    assert!(at == N);
    out
}
const CONFIGURATION_SERIAL: [u8; 67] = configuration(2, [&SERIAL_INTERFACES, &[], &[]]);
const CONFIGURATION_STORAGE: [u8; 32] = configuration(1, [&storage_interface(0), &[], &[]]);

/// Ce que le lecteur présente au PC.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Port série (version `etapes`, la console).
    Serial,
    /// Stockage de masse (dépôt de fichiers).
    Storage,
}

const LANGUAGES: [u8; 4] = [4, 3, 0x09, 0x04];
const MANUFACTURER: &str = "emulateur_echo_mini";
const PRODUCT: &str = "Echo Mini";
/// Le stockage de masse veut un numéro de série (12 caractères au moins).
const SERIAL_NUMBER: &str = "ECHOMINI0001";

const GET_STATUS: u8 = 0;
const CLEAR_FEATURE: u8 = 1;
const SET_INTERFACE: u8 = 0x0B;
/// Requêtes de la classe stockage : nombre de supports moins un, et remise à zéro.
const GET_MAX_LUN: u8 = 0xFE;
const STORAGE_RESET: u8 = 0xFF;
const SET_ADDRESS: u8 = 5;
const GET_DESCRIPTOR: u8 = 6;
const GET_CONFIGURATION: u8 = 8;
const SET_CONFIGURATION: u8 = 9;
const SET_LINE_CODING: u8 = 0x20;
const GET_LINE_CODING: u8 = 0x21;
const SET_CONTROL_LINE_STATE: u8 = 0x22;
const DESCRIPTOR_DEVICE: u8 = 1;
const DESCRIPTOR_CONFIGURATION: u8 = 2;
const DESCRIPTOR_STRING: u8 = 3;
const STRING_MAX: usize = 2 + 2 * 24;

// ---- État ----

const OUT_BYTES: usize = 4096;
/// Au moins un paquet : le point OUT ne s'ouvre que s'il en reste la place.
const IN_BYTES: usize = 2 * BULK_SIZE;

struct Serial {
    started: bool,
    mode: Mode,
    configured: bool,
    /// Le PC a ouvert le port (DTR) : avant, ce qui part se perdrait.
    open: bool,
    setup: [u8; 8],
    line_coding: [u8; 7],
    /// En attente des 7 octets de SET_LINE_CODING.
    line_coding_coming: bool,
    /// Vers le PC : anneau d'octets, et taille du paquet en cours d'envoi.
    out: [u8; OUT_BYTES],
    out_start: usize,
    out_len: usize,
    sending: usize,
    /// Venus du PC, pas encore lus.
    input: [u8; IN_BYTES],
    input_len: usize,
    /// Le point OUT des données attend un paquet. Suivi ici, pas lu dans `DOEPCTL` : après le
    /// disque (même point 1) puis un reset, le bit d'activation y restait, le point répondait
    /// NAK à jamais, et la console devenait sourde.
    data_out_armed: bool,
    lost: u32,
}

/// 115200 bauds, 8 bits, sans parité : sans effet sur l'USB, rendu tel quel au PC.
const DEFAULT_LINE: [u8; 7] = [0x00, 0xC2, 0x01, 0x00, 0, 0, 8];

/// Tout à zéro au départ : l'état va en .bss et ne grossit pas l'image.
static mut SERIAL: Serial = Serial {
    started: false,
    mode: Mode::Serial,
    configured: false,
    open: false,
    setup: [0; 8],
    line_coding: [0; 7],
    line_coding_coming: false,
    out: [0; OUT_BYTES],
    out_start: 0,
    out_len: 0,
    sending: 0,
    input: [0; IN_BYTES],
    input_len: 0,
    data_out_armed: false,
    lost: 0,
};

fn serial() -> &'static mut Serial {
    unsafe { &mut *core::ptr::addr_of_mut!(SERIAL) }
}

fn wait_for(address: u32, mask: u32, set: bool) {
    for _ in 0..CORE_RESET_LIMIT {
        if (reg::read(address) & mask != 0) == set {
            return;
        }
    }
}

/// Met le contrôleur en route et se présente au PC comme `mode`. À appeler une fois, câble
/// branché.
pub fn start(mode: Mode) {
    for (address, value) in GATE_OPEN {
        reg::write(address, value);
        clock::delay_us(GATE_SETTLE_US);
    }
    for bit in RESET_ORDER {
        reg::write(CRU_RESETS, 1 << (16 + bit));
        clock::delay_ms(RESET_SETTLE_MS);
    }
    for (address, value) in PHY_SETUP {
        reg::write(address, value);
    }
    clock::delay_ms(PHY_SETTLE_MS);
    for (address, value) in PHY_TUNING {
        reg::write(address, value);
    }
    // Le cœur, comme l'origine : déconnecté le temps des réglages.
    reg::modify(DCTL, |v| v | SOFT_DISCONNECT);
    wait_for(GRSTCTL, AHB_IDLE, true);
    reg::write(GRSTCTL, CORE_SOFT_RESET);
    wait_for(GRSTCTL, CORE_SOFT_RESET, false);
    reg::write(PCGCCTL, 0);
    reg::write(GAHBCFG, AHB_CONFIG);
    reg::write(DCFG, 0); // high speed, adresse 0
    flush();
    reg::write(DIEPMSK, 0);
    reg::write(DOEPMSK, 0);
    reg::write(DAINTMSK, 0);
    reg::write(GINTSTS, u32::MAX);
    reg::write(GOTGINT, u32::MAX);
    reg::write(GINTMSK, 0);
    let s = serial();
    (s.started, s.configured, s.open, s.sending) = (true, false, false, 0);
    s.mode = mode;
    storage::reset();
    crate::clock::on_change(hold_for_clock_change, release_after_clock_change);
    s.line_coding = DEFAULT_LINE;
    reg::modify(DCTL, |v| v & !SOFT_DISCONNECT);
}

/// Temps débranché, pour que le PC voie partir l'appareil avant qu'il revienne.
const REPLUG_MS: u32 = 300;

/// Se présente de nouveau au PC, autrement : débranchement logiciel, puis retour sous `mode`.
pub fn present(mode: Mode) {
    let s = serial();
    if !s.started {
        return start(mode);
    }
    if s.mode == mode {
        return;
    }
    reg::modify(DCTL, |v| v | SOFT_DISCONNECT);
    clock::delay_ms(REPLUG_MS);
    let s = serial();
    (s.configured, s.open, s.sending) = (false, false, 0);
    s.mode = mode;
    storage::reset();
    reg::modify(DCTL, |v| v & !SOFT_DISCONNECT);
}

/// Configuration matérielle du contrôleur (`GHWCFG2`, `GHWCFG4`) : nombre de points, FIFO…
pub fn hardware() -> (u32, u32) {
    (reg::read(BASE + 0x048), reg::read(BASE + 0x050))
}

fn flush() {
    reg::write(GRSTCTL, FLUSH_ALL_TX);
    wait_for(GRSTCTL, 1 << 5, false);
    reg::write(GRSTCTL, FLUSH_RX);
    wait_for(GRSTCTL, FLUSH_RX, false);
}

/// Vrai une fois `start` appelé.
pub fn started() -> bool {
    serial().started
}

/// Vrai quand un PC a ouvert le port série.
pub fn connected() -> bool {
    serial().open
}

/// Vrai quand un PC a reconnu le lecteur (port configuré), même s'il n'a pas le port ouvert.
pub fn enumerated() -> bool {
    serial().configured
}

/// Traite ce que le PC a envoyé et envoie ce qui attend. À appeler souvent.
pub fn poll() {
    if !serial().started {
        return;
    }
    // Câble retiré : le contrôleur s'arrête, et repartira de zéro (horloges, PHY, cœur) au
    // prochain branchement, comme l'origine. Sans cela, rebranché, il ne répondait plus au PC
    // (descripteur illisible, vrai lecteur).
    if !cable() {
        reg::modify(DCTL, |v| v | SOFT_DISCONNECT);
        let s = serial();
        (s.started, s.configured, s.open, s.sending) = (false, false, false, 0);
        storage::reset();
        return;
    }
    let status = reg::read(GINTSTS);
    if status & USBRST != 0 {
        reg::write(GINTSTS, USBRST);
        on_reset();
    }
    if status & ENUMDNE != 0 {
        reg::write(GINTSTS, ENUMDNE);
        arm_ep0_out();
    }
    while reg::read(GINTSTS) & RXFLVL != 0 {
        receive();
    }
    for n in 0..=NOTIFY_EP {
        let data = reg::read(doepint(n));
        reg::write(doepint(n), data);
    }
    for n in 0..=NOTIFY_EP {
        let flags = reg::read(diepint(n));
        reg::write(diepint(n), flags);
    }
    match serial().mode {
        Mode::Serial => {
            send_pending();
            rearm_data_out();
        }
        Mode::Storage if serial().configured => storage::poll(),
        Mode::Storage => {}
    }
}

fn on_reset() {
    let s = serial();
    s.configured = false;
    s.open = false;
    s.sending = 0;
    reg::modify(DCFG, |v| v & !ADDRESS_MASK);
    // Un point resté actif d'avant le reset ne recevrait plus rien : le PC réinitialise le
    // lecteur quand une commande du disque tarde, et la console devenait sourde ensuite.
    for ep in 1..=NOTIFY_EP {
        for control in [diepctl(ep), doepctl(ep)] {
            if reg::read(control) & EPENA != 0 {
                reg::modify(control, |v| v | EPDIS | SNAK);
            }
        }
    }
    flush();
    storage::reset();
    for n in 0..=NOTIFY_EP {
        reg::write(diepint(n), u32::MAX);
        reg::write(doepint(n), u32::MAX);
    }
}

fn arm_ep0_out() {
    reg::write(doeptsiz(0), SETUP_COUNT | 1 << PACKET_SHIFT | EP0_SIZE as u32);
    reg::write(doepctl(0), EPENA | CNAK);
}

/// À appeler juste avant un changement d'horloge du cœur : le contrôleur répond NAK au PC sur
/// tous ses points, qui réessaie ensuite tout seul. Pendant le changement, tout tourne un
/// instant sur le quartz à 24 MHz, trop lent pour l'USB haute vitesse : un paquet qui passait
/// alors figeait le contrôleur pour de bon (vrai lecteur, au lancement ou à la fin d'un
/// morceau, quand la vitesse change). Inscrite auprès de `clock` par `start`.
fn hold_for_clock_change() {
    reg::modify(DCTL, |v| v | SET_IN_NAK | SET_OUT_NAK);
    for _ in 0..NAK_WAIT_LIMIT {
        let status = reg::read(GINTSTS);
        if status & IN_NAK_EFFECTIVE != 0 && status & OUT_NAK_EFFECTIVE != 0 {
            break;
        }
        // Le NAK de sortie ne prend effet qu'une fois la FIFO de réception vidée.
        if status & RXFLVL != 0 {
            receive();
        }
    }
    // Le NAK n'arrête que les paquets à venir : celui qui attend dans la FIFO d'émission
    // (partagée) pouvait y rester à moitié parti. La FIFO ne laissait plus que 4 octets de
    // place, les paquets suivants sortaient par 4 octets, puis plus rien. On arrête les points
    // d'envoi, on vide la FIFO, et le paquet repart de l'anneau, où il est encore.
    for ep in [DATA_EP, NOTIFY_EP] {
        if reg::read(diepctl(ep)) & EPENA != 0 {
            reg::modify(diepctl(ep), |v| v | EPDIS | SNAK);
            wait_for(diepint(ep), EP_DISABLED, true);
            reg::write(diepint(ep), EP_DISABLED);
        }
    }
    storage::packet_dropped();
    reg::write(GRSTCTL, FLUSH_ALL_TX);
    wait_for(GRSTCTL, 1 << 5, false);
    serial().sending = 0;
}

/// Rouvre le contrôleur après le changement d'horloge.
fn release_after_clock_change() {
    reg::modify(DCTL, |v| v | CLEAR_IN_NAK | CLEAR_OUT_NAK);
}

/// Prend une entrée de la FIFO de réception.
fn receive() {
    let status = reg::read(GRXSTSP);
    let ep = status & 0xF;
    let count = (status >> 4 & 0x7FF) as usize;
    let mut bytes = [0u8; BULK_SIZE];
    let mut at = 0;
    while at < count {
        let word = reg::read(FIFO).to_le_bytes();
        for b in word {
            if at < count && at < BULK_SIZE {
                bytes[at] = b;
            }
            at += 1;
        }
    }
    let data = &bytes[..count.min(BULK_SIZE)];
    let s = serial();
    match (status >> 17 & 0xF, ep) {
        (SETUP_DATA, 0) if data.len() == 8 => s.setup.copy_from_slice(data),
        // Traitée dès la fin de la phase SETUP, avant les données qui la suivent peut-être
        // déjà dans la FIFO (SET_LINE_CODING) : sinon elles arrivaient trop tôt et se perdaient.
        (SETUP_COMPLETE, 0) => on_setup(),
        (OUT_DATA, 0) if s.line_coding_coming && data.len() == 7 => {
            s.line_coding.copy_from_slice(data);
            s.line_coding_coming = false;
            send_ep0(&[]);
        }
        (OUT_DATA, storage::EP) if s.mode == Mode::Storage => storage::on_out(data),
        (OUT_DATA, DATA_EP) => {
            s.data_out_armed = false;
            for b in data {
                if s.input_len < IN_BYTES {
                    s.input[s.input_len] = *b;
                    s.input_len += 1;
                }
            }
        }
        _ => {}
    }
}

/// Envoie au plus 127 octets sur le point 0 (une réponse de requête), ou un paquet vide.
fn send_ep0(data: &[u8]) {
    let packets = data.len().div_ceil(EP0_SIZE).max(1) as u32;
    reg::write(dieptsiz(0), packets << PACKET_SHIFT | data.len() as u32);
    reg::write(diepctl(0), EPENA | CNAK);
    write_fifo(0, data);
}

fn write_fifo(ep: u32, data: &[u8]) {
    let fifo = FIFO + FIFO_STRIDE * ep;
    let mut words = data.chunks_exact(4);
    for word in &mut words {
        reg::write(fifo, u32::from_le_bytes([word[0], word[1], word[2], word[3]]));
    }
    let rest = words.remainder();
    if !rest.is_empty() {
        let mut word = [0u8; 4];
        word[..rest.len()].copy_from_slice(rest);
        reg::write(fifo, u32::from_le_bytes(word));
    }
}

fn stall_ep0() {
    reg::modify(diepctl(0), |v| v | STALL);
    reg::modify(doepctl(0), |v| v | STALL);
}

fn on_setup() {
    let s = serial();
    let setup = s.setup;
    let value = u16::from_le_bytes([setup[2], setup[3]]);
    let length = u16::from_le_bytes([setup[6], setup[7]]) as usize;
    arm_ep0_out();
    let reply = |data: &[u8]| send_ep0(&data[..data.len().min(length)]);
    match setup[1] {
        GET_DESCRIPTOR => {
            let mut text = [0u8; STRING_MAX];
            match ((value >> 8) as u8, value as u8) {
                (DESCRIPTOR_DEVICE, _) => reply(match s.mode {
                    Mode::Serial => &DEVICE_SERIAL,
                    Mode::Storage => &DEVICE_STORAGE,
                }),
                (DESCRIPTOR_CONFIGURATION, _) => reply(match s.mode {
                    Mode::Serial => &CONFIGURATION_SERIAL,
                    Mode::Storage => &CONFIGURATION_STORAGE,
                }),
                (DESCRIPTOR_STRING, 0) => reply(&LANGUAGES),
                (DESCRIPTOR_STRING, 1) => reply(string(MANUFACTURER, &mut text)),
                (DESCRIPTOR_STRING, 2) => reply(string(PRODUCT, &mut text)),
                (DESCRIPTOR_STRING, 3) => reply(string(SERIAL_NUMBER, &mut text)),
                _ => stall_ep0(),
            }
        }
        SET_ADDRESS => {
            // Avant la réponse : le contrôleur l'applique après le paquet de statut.
            reg::modify(DCFG, |v| (v & !ADDRESS_MASK) | (value as u32 & 0x7F) << ADDRESS_SHIFT);
            send_ep0(&[]);
        }
        SET_CONFIGURATION => {
            configure();
            send_ep0(&[]);
        }
        GET_CONFIGURATION => reply(&[s.configured as u8]),
        GET_STATUS => reply(&[0, 0]),
        // Le PC débloque un point (après une erreur) : on ne bloque jamais, il repart à DATA0.
        CLEAR_FEATURE if setup[0] & 0x1F == 2 => {
            let ep = setup[4] as u32 & 0xF;
            let control = if setup[4] & 0x80 != 0 { diepctl(ep) } else { doepctl(ep) };
            reg::modify(control, |v| (v & !STALL) | SETD0PID);
            send_ep0(&[]);
        }
        CLEAR_FEATURE | SET_INTERFACE => send_ep0(&[]),
        GET_MAX_LUN if setup[0] & 0x60 == 0x20 => reply(&[storage::LUNS as u8 - 1]),
        STORAGE_RESET if setup[0] & 0x60 == 0x20 => {
            storage::reset();
            send_ep0(&[]);
        }
        SET_LINE_CODING => s.line_coding_coming = true,
        GET_LINE_CODING => reply(&s.line_coding.clone()),
        SET_CONTROL_LINE_STATE => {
            let open = value & 1 != 0;
            // À l'ouverture, on repart à vide : ce qui attendait date d'avant.
            if open && !s.open && s.sending == 0 {
                (s.out_start, s.out_len) = (0, 0);
            }
            s.open = open;
            send_ep0(&[]);
        }
        _ if setup[0] & 0x60 == 0 => stall_ep0(),
        _ => send_ep0(&[]),
    }
}

fn string<'a>(text: &str, out: &'a mut [u8; STRING_MAX]) -> &'a [u8] {
    let mut len = 2;
    for c in text.chars() {
        if len + 2 > STRING_MAX {
            break;
        }
        out[len] = c as u8;
        len += 2;
    }
    (out[0], out[1]) = (len as u8, DESCRIPTOR_STRING);
    &out[..len]
}

/// Active les points de la ligne série.
fn configure() {
    // FIFO d'émission 0, la partagée, comme l'origine (DIEPCTL1 = 0x18088200) : avec la FIFO 1,
    // que ce contrôleur n'a pas, le vrai lecteur envoyait une ligne, 4 octets de déchets,
    // puis plus rien.
    let bulk = USB_ACTIVE | SETD0PID | BULK << TYPE_SHIFT | BULK_SIZE as u32;
    reg::write(diepctl(DATA_EP), bulk | SNAK);
    reg::write(doepctl(DATA_EP), bulk | SNAK);
    let s = serial();
    if s.mode == Mode::Serial {
        reg::write(diepctl(NOTIFY_EP), USB_ACTIVE | SETD0PID | INTERRUPT << TYPE_SHIFT | NOTIFY_SIZE | SNAK);
    }
    storage::reset();
    s.configured = true;
    s.sending = 0;
    s.data_out_armed = false;
}

/// Le point OUT des données reste ouvert à un paquet tant qu'il reste de la place.
fn rearm_data_out() {
    let s = serial();
    if !s.configured || s.data_out_armed || s.input_len + BULK_SIZE > IN_BYTES {
        return;
    }
    s.data_out_armed = true;
    reg::write(doeptsiz(DATA_EP), 1 << PACKET_SHIFT | BULK_SIZE as u32);
    reg::modify(doepctl(DATA_EP), |v| v | EPENA | CNAK);
}

/// Envoie le paquet suivant quand le précédent est parti.
fn send_pending() {
    let s = serial();
    if !s.configured {
        return;
    }
    if s.sending != 0 {
        if reg::read(diepctl(DATA_EP)) & EPENA != 0 {
            return;
        }
        s.out_start = (s.out_start + s.sending) % OUT_BYTES;
        s.out_len -= s.sending;
        s.sending = 0;
    }
    if s.out_len == 0 || !s.open {
        return;
    }
    // Contigu dans l'anneau, au plus un paquet, et pas plus que la place dans la FIFO.
    let room = (reg::read(GNPTXSTS) & 0xFFFF) as usize * 4;
    let count = s.out_len.min(BULK_SIZE).min(OUT_BYTES - s.out_start).min(room);
    if count == 0 {
        return;
    }
    let mut packet = [0u8; BULK_SIZE];
    packet[..count].copy_from_slice(&s.out[s.out_start..s.out_start + count]);
    reg::write(dieptsiz(DATA_EP), 1 << PACKET_SHIFT | count as u32);
    reg::modify(diepctl(DATA_EP), |v| v | EPENA | CNAK);
    write_fifo(DATA_EP, &packet[..count]);
    s.sending = count;
}

/// Ajoute des octets à envoyer au PC. Port fermé ou anneau plein, ils sont perdus (comptés) :
/// gardées sans lecteur, les lignes remplissaient l'anneau, et la réponse suivante, attendue
/// par le PC qui venait d'ouvrir le port, se perdait.
pub fn write(bytes: &[u8]) {
    let s = serial();
    if !s.started || !s.open {
        return;
    }
    for b in bytes {
        if s.out_len == OUT_BYTES {
            s.lost += 1;
            continue;
        }
        s.out[(s.out_start + s.out_len) % OUT_BYTES] = *b;
        s.out_len += 1;
    }
}

/// Octets pas encore partis vers le PC.
pub fn pending() -> usize {
    serial().out_len
}

/// Octets perdus faute de place.
pub fn lost() -> u32 {
    serial().lost
}

/// Prend ce que le PC a envoyé.
pub fn read(into: &mut [u8]) -> usize {
    let s = serial();
    let count = s.input_len.min(into.len());
    into[..count].copy_from_slice(&s.input[..count]);
    s.input.copy_within(count..s.input_len, 0);
    s.input_len -= count;
    count
}
