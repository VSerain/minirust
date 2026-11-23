//! Stockage de masse USB (classe 08, sous-classe 06 SCSI, protocole 50 « Bulk-Only ») : le PC
//! voit les supports du lecteur comme des disques, et y dépose ses fichiers.
//!
//! Chaque échange : le PC envoie un bloc de commande de 31 octets (`USBC`, CBW), puis des
//! données dans un sens ou dans l'autre, puis le lecteur répond par un bloc d'état de 13
//! octets (`USBS`, CSW). Les commandes sont des commandes SCSI (lire, écrire, capacité…).
//!
//! Tout se fait par `poll`, sans attendre : un secteur lu ou écrit à la fois au plus, par
//! paquets de 512 octets. Le lecteur ne bloque jamais le point de sortie (pas de STALL) : une
//! réponse plus courte que prévu finit par un paquet court, et l'écart part dans le CSW.
//!
//! Un support n'est présenté qu'une fois `attach` appelé (écran « USB connecté ») : avant, le
//! PC le voit « sans support », comme un lecteur de cartes vide. Le PC ne peut rien toucher
//! hors de la zone donnée (`Lun`) : la zone système de la mémoire interne reste hors d'atteinte.
use super::{reg, write_fifo, BULK_SIZE, GNPTXSTS};
/// `GNPTXSTS` : place libre dans la file des requêtes d'émission (bits 23:16).
const QUEUE_SHIFT: u32 = 16;
/// Octets d'une commande IN au plus : le compteur de `DIEPTSIZ` n'a que 11 bits sur ce
/// contrôleur (`GHWCFG3` = `0x01340480`), 2047 octets. Une commande de 4096 octets n'envoyait
/// rien sur le vrai lecteur. Trois paquets pleins.
const MAX_TRANSFER: usize = 3 * BULK_SIZE;
use super::{diepctl, dieptsiz, doepctl, doeptsiz, CNAK, EPENA, PACKET_SHIFT};
use crate::mmc::{Host, SECTOR};

/// Point bulk IN et OUT du stockage, comme l'origine. Le contrôleur n'a que deux points IN en
/// plus du point 0 (`GHWCFG4`) : le port série les prend tous les deux, et le stockage ne peut
/// pas se présenter avec lui.
pub(super) const EP: u32 = 1;
/// Supports présentés au PC : mémoire interne, carte SD.
pub const LUNS: usize = 2;
/// Tampon propre, pour les réponses courtes ; les secteurs passent par le tampon prêté à
/// `attach` (l'anneau du son, libre pendant la session) : une commande à la carte pour 128 Ko
/// au lieu de 4 Ko. À 4 Ko, la lecture plafonnait à 2 Mo/s sur le vrai lecteur.
const SMALL: usize = SECTOR;
const CBW_BYTES: usize = 31;
const CSW_BYTES: usize = 13;
const CBW_SIGNATURE: &[u8; 4] = b"USBC";
const CSW_SIGNATURE: &[u8; 4] = b"USBS";
const PASSED: u8 = 0;
const FAILED: u8 = 1;

/// Un support : `sectors` secteurs à partir de `first`, sur `host`.
#[derive(Clone, Copy)]
pub struct Lun {
    pub host: Host,
    pub first: u32,
    pub sectors: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// En attente d'un CBW.
    Command,
    /// Envoie `buffer`, puis la suite des secteurs à lire, puis le CSW.
    DataIn,
    /// Reçoit des données, écrites sur le support (ou ignorées), puis le CSW.
    DataOut,
    /// Envoie le CSW, puis attend le CBW suivant.
    Status,
}

/// Erreur rendue au PC par REQUEST SENSE : clé, code, qualificatif.
type Sense = (u8, u8, u8);
const NO_SENSE: Sense = (0, 0, 0);
const NOT_PRESENT: Sense = (0x02, 0x3A, 0x00);
const CHANGED: Sense = (0x06, 0x28, 0x00);
const BAD_COMMAND: Sense = (0x05, 0x20, 0x00);
const OUT_OF_RANGE: Sense = (0x05, 0x21, 0x00);
const READ_ERROR: Sense = (0x03, 0x11, 0x00);
const WRITE_ERROR: Sense = (0x03, 0x0C, 0x00);

struct Storage {
    luns: [Option<Lun>; LUNS],
    /// Support éjecté par le PC.
    ejected: [bool; LUNS],
    /// Support qui vient d'apparaître : la commande suivante le signale (UNIT ATTENTION).
    changed: [bool; LUNS],
    sense: [Sense; LUNS],
    stage: Stage,
    tag: [u8; 4],
    /// Octets annoncés par le CBW, et ceux pas encore échangés.
    expected: u32,
    left: u32,
    status: u8,
    lun: usize,
    /// Secteurs à lire ou à écrire, au-delà de `buffer`.
    lba: u32,
    sectors: u32,
    /// Données écrites sur le support (sinon reçues puis oubliées).
    writing: bool,
    small: [u8; SMALL],
    /// Tampon prêté pour les secteurs (vide sans session).
    lent: *mut u8,
    lent_len: usize,
    length: usize,
    position: usize,
    /// Envoi IN en cours (plusieurs paquets d'une commande), sa taille, et les octets déjà mis
    /// dans la FIFO.
    sending: bool,
    sent: usize,
    pushed: usize,
    /// Le dernier paquet de données était plein : sans paquet court, le PC en attendrait d'autres.
    full_packet: bool,
    out_armed: bool,
    /// Commandes reçues, pour le diagnostic.
    commands: u32,
    stats: Stats,
    /// Début de la commande de lecture en cours (µs).
    read_started: u32,
}

static mut STORAGE: Storage = Storage {
    luns: [None; LUNS],
    ejected: [false; LUNS],
    changed: [false; LUNS],
    sense: [NO_SENSE; LUNS],
    stage: Stage::Command,
    tag: [0; 4],
    expected: 0,
    left: 0,
    status: PASSED,
    lun: 0,
    lba: 0,
    sectors: 0,
    writing: false,
    small: [0; SMALL],
    lent: core::ptr::null_mut(),
    lent_len: 0,
    length: 0,
    position: 0,
    sending: false,
    sent: 0,
    pushed: 0,
    full_packet: false,
    out_armed: false,
    commands: 0,
    stats: Stats { read_bytes: 0, read_us: 0, media_read_us: 0, write_bytes: 0, write_us: 0, media_write_us: 0, fifo_us: 0, transfers: 0 },
    read_started: 0,
};

/// Où passe le temps des transferts : lecture et écriture du support, et durée totale des
/// commandes READ et WRITE (microsecondes).
#[derive(Clone, Copy)]
pub struct Stats {
    pub read_bytes: u32,
    pub read_us: u32,
    pub media_read_us: u32,
    pub write_bytes: u32,
    pub write_us: u32,
    pub media_write_us: u32,
    /// Temps passé à remplir la FIFO d'émission, et nombre de commandes IN.
    pub fifo_us: u32,
    pub transfers: u32,
}

/// Les compteurs de temps depuis le démarrage.
pub fn stats() -> Stats {
    storage().stats
}

fn storage() -> &'static mut Storage {
    unsafe { &mut *core::ptr::addr_of_mut!(STORAGE) }
}

/// Le tampon en service : le prêté s'il y en a un, sinon le petit.
fn buffer() -> &'static mut [u8] {
    let s = storage();
    if s.lent.is_null() {
        return unsafe { &mut *core::ptr::addr_of_mut!(STORAGE.small) };
    }
    unsafe { core::slice::from_raw_parts_mut(s.lent, s.lent_len) }
}

/// Présente des supports au PC (`None` : sans support). Le PC les découvre à sa prochaine
/// question, comme une carte insérée dans un lecteur. `buffer` sert aux secteurs jusqu'à
/// `detach` (au moins un secteur, idéalement 128 Ko) : rien d'autre ne doit s'en servir.
pub fn attach(luns: [Option<Lun>; LUNS], buffer: &'static mut [u8]) {
    let s = storage();
    assert!(buffer.len() >= SECTOR);
    s.lent = buffer.as_mut_ptr();
    s.lent_len = buffer.len() / SECTOR * SECTOR;
    s.luns = luns;
    s.ejected = [false; LUNS];
    s.changed = [true; LUNS];
}

/// Retire les supports : le PC les voit de nouveau vides.
pub fn detach() {
    let s = storage();
    s.luns = [None; LUNS];
    // L'échange en cours, s'il y en a un, finira sur le petit tampon : le prêté est rendu.
    s.stage = Stage::Command;
    s.sending = false;
    (s.lent, s.lent_len, s.length, s.position) = (core::ptr::null_mut(), 0, 0, 0);
    s.changed = [true; LUNS];
}

/// Vrai quand le PC a éjecté tous les supports présentés.
pub fn all_ejected() -> bool {
    let s = storage();
    s.luns.iter().any(|lun| lun.is_some()) && s.luns.iter().zip(&s.ejected).all(|(lun, ejected)| lun.is_none() || *ejected)
}

/// Commandes reçues depuis le démarrage : le PC se sert-il du disque ?
pub fn commands() -> u32 {
    storage().commands
}

/// Le contrôleur vient d'être remis à zéro (reset du bus ou BOT reset).
pub(super) fn reset() {
    let s = storage();
    s.stage = Stage::Command;
    s.sending = false;
    s.out_armed = false;
}

/// Le paquet en cours d'envoi a été jeté (changement d'horloge) : il repartira.
pub(super) fn packet_dropped() {
    let s = storage();
    s.sending = false;
}

/// Un paquet est arrivé du PC sur le point OUT du stockage.
pub(super) fn on_out(data: &[u8]) {
    let s = storage();
    s.out_armed = false;
    match s.stage {
        Stage::Command => {
            if data.len() == CBW_BYTES && &data[..4] == CBW_SIGNATURE {
                command(data);
            }
        }
        Stage::DataOut => receive(data),
        _ => {}
    }
}

/// Fait avancer l'échange en cours. À appeler souvent.
pub(super) fn poll() {
    let s = storage();
    if s.sending {
        push();
        if reg::read(diepctl(EP)) & EPENA != 0 {
            return;
        }
        s.sending = false;
        s.position += s.sent;
        if s.stage == Stage::DataIn {
            s.left = s.left.saturating_sub(s.sent as u32);
            s.full_packet = s.sent > 0 && s.sent % BULK_SIZE == 0;
        }
    }
    match s.stage {
        Stage::Command | Stage::DataOut => arm_out(),
        Stage::DataIn => send_data(),
        Stage::Status => {
            if s.position >= s.length {
                s.stage = Stage::Command;
                arm_out();
            } else {
                send_rest();
            }
        }
    }
}

fn arm_out() {
    let s = storage();
    if s.out_armed {
        return;
    }
    s.out_armed = true;
    reg::write(doeptsiz(EP), 1 << PACKET_SHIFT | BULK_SIZE as u32);
    reg::modify(doepctl(EP), |v| v | EPENA | CNAK);
}

/// Envoie la suite du tampon, le recharge depuis le support, ou passe au CSW.
fn send_data() {
    let s = storage();
    if s.position < s.length {
        return send_rest();
    }
    if s.sectors > 0 {
        return read_next();
    }
    // Données plus courtes que demandé, et dernier paquet plein : un paquet vide clôt.
    if s.full_packet && s.left > 0 {
        s.full_packet = false;
        (s.length, s.position) = (0, 0);
        return start_transfer(0);
    }
    finish();
}

fn read_next() {
    let s = storage();
    let buffer = buffer();
    let count = (s.sectors as usize).min(buffer.len() / SECTOR);
    let bytes = count * SECTOR;
    let lun = s.luns[s.lun];
    let started = crate::clock::now_us();
    let result = match lun {
        Some(lun) if count == 1 => lun.host.read(lun.first + s.lba, (&mut buffer[..SECTOR]).try_into().unwrap()),
        Some(lun) => lun.host.read_blocks(lun.first + s.lba, &mut buffer[..bytes]),
        None => Err(crate::mmc::Error::Timeout),
    };
    s.stats.media_read_us = s.stats.media_read_us.wrapping_add(crate::clock::now_us().wrapping_sub(started));
    s.stats.read_bytes = s.stats.read_bytes.wrapping_add(bytes as u32);
    if result.is_err() {
        // Les phases doivent rester alignées : les octets partent quand même, faux, et le CSW
        // dit l'échec.
        buffer[..bytes].fill(0);
        fail(READ_ERROR);
    }
    s.lba += count as u32;
    s.sectors -= count as u32;
    (s.length, s.position) = (bytes, 0);
    send_rest();
}

/// Envoie le reste du tampon d'une seule commande IN : les paquets entrent dans la FIFO au fil
/// de la place (`push`). Un paquet à la fois, avec une attente entre chacun, plafonnait à
/// 1,3 Mo/s sur le vrai lecteur.
fn send_rest() {
    let s = storage();
    start_transfer((s.length - s.position).min(MAX_TRANSFER));
}

fn start_transfer(count: usize) {
    let s = storage();
    let packets = count.div_ceil(BULK_SIZE).max(1) as u32;
    reg::write(dieptsiz(EP), packets << PACKET_SHIFT | count as u32);
    reg::modify(diepctl(EP), |v| v | EPENA | CNAK);
    (s.sending, s.sent, s.pushed) = (true, count, 0);
    s.stats.transfers = s.stats.transfers.wrapping_add(1);
    push();
}

/// Met dans la FIFO d'émission les paquets suivants de l'envoi, tant qu'il y a la place (en
/// mots, et dans la file des requêtes : deux paquets d'avance sur ce contrôleur).
fn push() {
    let s = storage();
    while s.pushed < s.sent {
        let count = (s.sent - s.pushed).min(BULK_SIZE);
        let status = reg::read(GNPTXSTS);
        if ((status & 0xFFFF) as usize * 4) < count || (status >> QUEUE_SHIFT) & 0xFF == 0 {
            return;
        }
        let from = s.position + s.pushed;
        let started = crate::clock::now_us();
        write_fifo(EP, &buffer()[from..from + count]);
        s.stats.fifo_us = s.stats.fifo_us.wrapping_add(crate::clock::now_us().wrapping_sub(started));
        s.pushed += count;
    }
}

/// Données reçues du PC (WRITE ou données en trop).
fn receive(data: &[u8]) {
    let s = storage();
    let count = data.len().min(s.left as usize);
    s.left -= count as u32;
    if s.writing {
        let buffer = buffer();
        let take = count.min(buffer.len() - s.length);
        buffer[s.length..s.length + take].copy_from_slice(&data[..take]);
        s.length += take;
        // Par tampons entiers : une commande pour plusieurs secteurs.
        if s.length == buffer.len() || s.left == 0 || s.length / SECTOR >= s.sectors as usize {
            write_buffer();
        }
    }
    if s.left == 0 || data.len() < BULK_SIZE {
        finish();
    }
}

/// Écrit les secteurs complets du tampon (au plus ceux qui restent à écrire) et le vide.
fn write_buffer() {
    let s = storage();
    let count = (s.length / SECTOR).min(s.sectors as usize);
    if count > 0 {
        let started = crate::clock::now_us();
        let result = match s.luns[s.lun] {
            Some(lun) => lun.host.write_blocks(lun.first + s.lba, &buffer()[..count * SECTOR]),
            None => Err(crate::mmc::Error::Timeout),
        };
        s.stats.media_write_us = s.stats.media_write_us.wrapping_add(crate::clock::now_us().wrapping_sub(started));
        s.stats.write_bytes = s.stats.write_bytes.wrapping_add((count * SECTOR) as u32);
        if result.is_err() {
            fail(WRITE_ERROR);
        }
        s.lba += count as u32;
        s.sectors -= count as u32;
    }
    s.length = 0;
}

fn fail(sense: Sense) {
    let s = storage();
    s.status = FAILED;
    s.sense[s.lun] = sense;
}

/// Prépare le CSW : signature, étiquette, octets non échangés, état.
fn finish() {
    let s = storage();
    if s.read_started != 0 {
        let spent = crate::clock::now_us().wrapping_sub(s.read_started);
        if s.writing {
            s.stats.write_us = s.stats.write_us.wrapping_add(spent);
        } else {
            s.stats.read_us = s.stats.read_us.wrapping_add(spent);
        }
        s.read_started = 0;
    }
    s.stage = Stage::Status;
    let mut csw = [0u8; CSW_BYTES];
    csw[..4].copy_from_slice(CSW_SIGNATURE);
    csw[4..8].copy_from_slice(&s.tag);
    csw[8..12].copy_from_slice(&s.left.to_le_bytes());
    csw[12] = s.status;
    buffer()[..CSW_BYTES].copy_from_slice(&csw);
    (s.length, s.position) = (CSW_BYTES, 0);
    send_rest();
}

/// Réponse courte (INQUIRY, capacité…) : ce que le PC en veut, puis le CSW.
fn reply(data: &[u8]) {
    let s = storage();
    let count = data.len().min(s.expected as usize);
    buffer()[..count].copy_from_slice(&data[..count]);
    (s.length, s.position) = (count, 0);
    s.stage = Stage::DataIn;
    s.full_packet = false;
    if count == 0 && s.left > 0 {
        return start_transfer(0);
    }
    send_data();
}

/// Pas de données à échanger : le PC en attendait peut-être, on les saute.
fn no_data() {
    let s = storage();
    if s.left > 0 {
        return reply(&[]);
    }
    finish();
}

fn command(cbw: &[u8]) {
    let s = storage();
    s.commands += 1;
    s.tag.copy_from_slice(&cbw[4..8]);
    s.expected = u32::from_le_bytes([cbw[8], cbw[9], cbw[10], cbw[11]]);
    s.left = s.expected;
    s.status = PASSED;
    s.lun = (cbw[13] as usize & 0xF).min(LUNS - 1);
    (s.sectors, s.writing, s.length, s.position) = (0, false, 0, 0);
    let to_device = cbw[12] & 0x80 == 0 && s.expected > 0;
    let cdb = &cbw[15..31];
    let lun = s.luns[s.lun].filter(|_| !s.ejected[s.lun]);
    let present = lun.is_some();
    let op = cdb[0];
    // INQUIRY et REQUEST SENSE répondent toujours ; le reste attend un support présent, et
    // dit d'abord qu'il a changé.
    if !matches!(op, INQUIRY | REQUEST_SENSE) {
        if !present {
            fail(NOT_PRESENT);
            return skip(to_device);
        }
        if core::mem::take(&mut s.changed[s.lun]) {
            fail(CHANGED);
            return skip(to_device);
        }
    }
    match op {
        TEST_UNIT_READY | PREVENT_REMOVAL | VERIFY | SYNCHRONIZE_CACHE => no_data(),
        REQUEST_SENSE => {
            let (key, code, qualifier) = core::mem::replace(&mut s.sense[s.lun], NO_SENSE);
            let mut sense = [0u8; 18];
            (sense[0], sense[2], sense[7], sense[12], sense[13]) = (0x70, key, 10, code, qualifier);
            reply(&sense);
        }
        INQUIRY => {
            if cdb[1] & 1 != 0 {
                fail(BAD_COMMAND);
                return no_data();
            }
            let mut inquiry = [b' '; 36];
            // Disque, amovible (le PC demande s'il est là), SPC-2, format 2.
            inquiry[..8].copy_from_slice(&[0x00, 0x80, 0x04, 0x02, 31, 0, 0, 0]);
            inquiry[8..12].copy_from_slice(b"ECHO");
            let product: &[u8] = if s.lun == 0 { b"Mini interne" } else { b"Mini carte SD" };
            inquiry[16..16 + product.len()].copy_from_slice(product);
            inquiry[32..36].copy_from_slice(b"1.00");
            reply(&inquiry);
        }
        START_STOP => {
            // Éjecter : LoEj sans Start.
            if cdb[4] & 0x03 == 0x02 {
                s.ejected[s.lun] = true;
            }
            no_data();
        }
        MODE_SENSE_6 => reply(&[3, 0, 0, 0]),
        MODE_SENSE_10 => reply(&[0, 6, 0, 0, 0, 0, 0, 0]),
        READ_CAPACITY => {
            let sectors = lun.map_or(0, |lun| lun.sectors);
            let mut capacity = [0u8; 8];
            capacity[..4].copy_from_slice(&sectors.saturating_sub(1).to_be_bytes());
            capacity[4..].copy_from_slice(&(SECTOR as u32).to_be_bytes());
            reply(&capacity);
        }
        READ_FORMAT_CAPACITIES => {
            let sectors = lun.map_or(0, |lun| lun.sectors);
            let mut list = [0u8; 12];
            list[3] = 8;
            list[4..8].copy_from_slice(&sectors.to_be_bytes());
            list[8] = 0x02; // support formaté
            list[9..12].copy_from_slice(&(SECTOR as u32).to_be_bytes()[1..]);
            reply(&list);
        }
        READ_10 | WRITE_10 => {
            let lba = u32::from_be_bytes([cdb[2], cdb[3], cdb[4], cdb[5]]);
            let count = u16::from_be_bytes([cdb[7], cdb[8]]) as u32;
            let sectors = lun.map_or(0, |lun| lun.sectors);
            let reading = op == READ_10;
            if lba.checked_add(count).map_or(true, |end| end > sectors) || to_device == reading {
                fail(OUT_OF_RANGE);
                return skip(to_device);
            }
            // Pas plus que ce que le PC a prévu d'échanger.
            (s.lba, s.sectors) = (lba, count.min(s.expected / SECTOR as u32));
            s.read_started = crate::clock::now_us();
            if reading {
                s.stage = Stage::DataIn;
                send_data();
            } else {
                s.writing = true;
                s.stage = Stage::DataOut;
                if s.left == 0 {
                    finish();
                }
            }
        }
        _ => {
            fail(BAD_COMMAND);
            skip(to_device);
        }
    }
}

/// Commande refusée : les données éventuelles sont sautées, puis le CSW.
fn skip(to_device: bool) {
    let s = storage();
    if to_device {
        s.stage = Stage::DataOut;
        return;
    }
    no_data();
}

const TEST_UNIT_READY: u8 = 0x00;
const REQUEST_SENSE: u8 = 0x03;
const INQUIRY: u8 = 0x12;
const MODE_SENSE_6: u8 = 0x1A;
const START_STOP: u8 = 0x1B;
const PREVENT_REMOVAL: u8 = 0x1E;
const READ_FORMAT_CAPACITIES: u8 = 0x23;
const READ_CAPACITY: u8 = 0x25;
const READ_10: u8 = 0x28;
const WRITE_10: u8 = 0x2A;
const VERIFY: u8 = 0x2F;
const SYNCHRONIZE_CACHE: u8 = 0x35;
const MODE_SENSE_10: u8 = 0x5A;
