//! Dialogue avec le module Bluetooth : recherche, connexion, état.
//!
//! Tout passe par des trames ASCII commençant par `C`, voir `docs/HARDWARE_API.md`. `poll`
//! s'appelle en boucle, sans jamais attendre.
use crate::engine::trace;
use crate::resources::texts::Label;
use core::sync::atomic::{AtomicBool, Ordering};
use minirust_sdk::{bluetooth, clock};

pub const MAX_DEVICES: usize = 8;
const ADDRESS_BYTES: usize = 6;
const BUFFER_BYTES: usize = 96;
const STATUS_EVERY_MS: u32 = 1000;
/// Entre deux tentatives de reconnexion au casque connu.
const RETRY_MS: u32 = 20_000;
/// Sans casque connecté pendant ce temps, le module est coupé, pour la batterie.
const IDLE_OFF_MS: u32 = 5 * 60_000;
const SCAN: &[u8] = b"CS00\0";
const STATUS: &[u8] = b"CQ00\0";
const DISCONNECT: &[u8] = b"CT00\0";
const CONNECT_HEAD: &[u8] = b"CL06";
const RECONNECT_HEAD: &[u8] = b"CH06";

/// Vrai quand le module est allumé : la barre du haut montre alors son icône.
static POWERED: AtomicBool = AtomicBool::new(false);

pub fn is_on() -> bool {
    POWERED.load(Ordering::Relaxed)
}

#[derive(Clone, Copy)]
pub struct Device {
    pub address: [u8; ADDRESS_BYTES],
    pub name: Label,
}

const NO_DEVICE: Device = Device { address: [0; ADDRESS_BYTES], name: Label::EMPTY };

/// Bouton pressé sur le casque.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Headset {
    Previous,
    Next,
    /// `CC` : le casque demande la lecture.
    Play,
    /// `CP` : le casque demande la pause. Le module simulé ne l'envoie pas ; le vrai, si.
    Pause,
}

/// Issue de la dernière tentative de connexion.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Connection {
    None,
    Pending,
    Done,
    Failed,
}

pub struct Bluetooth {
    ready: bool,
    wants_scan: bool,
    scanning: bool,
    devices: [Device; MAX_DEVICES],
    count: usize,
    connection: Connection,
    connected: Option<Device>,
    /// Dernier appareil connecté, gardé pour « appareils appairés ».
    paired: Option<Device>,
    wants_reconnect: bool,
    /// On cherche à rester connecté à `paired` : sans connexion, on le rappelle toutes les
    /// `RETRY_MS`. Faux après une déconnexion voulue, ou pendant une recherche.
    keep_connected: bool,
    next_retry: u32,
    /// Dernier instant où un casque était connecté (ou le module allumé, ou une recherche lancée).
    last_connected: u32,
    /// Dernier bouton du casque, pas encore traité.
    headset: Option<Headset>,
    buffer: [u8; BUFFER_BYTES],
    length: usize,
    next_status: u32,
}

fn digits(bytes: &[u8]) -> Option<usize> {
    let (a, b) = (bytes[0], bytes[1]);
    (a.is_ascii_digit() && b.is_ascii_digit()).then(|| (a - b'0') as usize * 10 + (b - b'0') as usize)
}

/// Une adresse suivie d'un nom.
fn parse_device(payload: &[u8]) -> Option<Device> {
    let address = payload.get(..ADDRESS_BYTES)?.try_into().ok()?;
    let mut name = Label::EMPTY;
    match core::str::from_utf8(&payload[ADDRESS_BYTES..]) {
        Ok(text) => text.encode_utf16().for_each(|unit| name.push(unit)),
        Err(_) => payload[ADDRESS_BYTES..].iter().for_each(|byte| name.push(*byte as u16)),
    }
    Some(Device { address, name })
}

impl Bluetooth {
    pub fn new() -> Bluetooth {
        Bluetooth {
            ready: false,
            wants_scan: false,
            scanning: false,
            devices: [NO_DEVICE; MAX_DEVICES],
            count: 0,
            connection: Connection::None,
            connected: None,
            paired: None,
            wants_reconnect: false,
            keep_connected: false,
            next_retry: 0,
            last_connected: 0,
            headset: None,
            buffer: [0; BUFFER_BYTES],
            length: 0,
            next_status: 0,
        }
    }

    pub fn is_on(&self) -> bool {
        is_on()
    }

    pub fn power(&mut self, on: bool) {
        if on == is_on() {
            return;
        }
        trace::step(if on { "BT: MODULE ALLUME" } else { "BT: MODULE ETEINT" });
        POWERED.store(on, Ordering::Relaxed);
        bluetooth::power(on);
        (self.ready, self.wants_scan, self.scanning, self.length) = (false, false, false, 0);
        self.connected = None;
        self.connection = Connection::None;
        self.keep_connected = false;
        self.last_connected = clock::now_ms();
    }

    /// Vrai si le module est allumé depuis `IDLE_OFF_MS` sans casque connecté.
    pub fn idle_too_long(&self) -> bool {
        is_on() && self.connected.is_none() && clock::now_ms().wrapping_sub(self.last_connected) >= IDLE_OFF_MS
    }

    /// Lance une recherche, dès que le module est prêt.
    pub fn scan(&mut self) {
        self.keep_connected = false;
        self.last_connected = clock::now_ms();
        self.count = 0;
        self.scanning = true;
        self.wants_scan = true;
    }

    pub fn devices(&self) -> &[Device] {
        &self.devices[..self.count]
    }

    pub fn connected(&self) -> Option<&Device> {
        self.connected.as_ref()
    }

    pub fn paired(&self) -> Option<&Device> {
        self.paired.as_ref()
    }

    pub fn connection(&self) -> Connection {
        self.connection
    }

    pub fn connect(&mut self, device: Device) {
        self.connection = Connection::Pending;
        self.paired = Some(device);
        self.keep_connected = true;
        self.next_retry = clock::now_ms().wrapping_add(RETRY_MS);
        self.last_connected = clock::now_ms();
        send_to(CONNECT_HEAD, &device.address);
    }

    /// Suspend les demandes d'état (`CQ00`) pendant `ms` : l'origine se tait ~5 s après `CC`
    /// ou `CP`. Version `etapes`, pour l'essayer (`bt calme`).
    #[cfg_attr(not(feature = "etapes"), allow(dead_code))]
    pub fn quiet_for(&mut self, ms: u32) {
        self.next_status = clock::now_ms().wrapping_add(ms);
    }

    pub fn disconnect(&mut self) {
        self.keep_connected = false;
        send(DISCONNECT);
    }

    /// Rappelle un appareil déjà connecté, dès que le module est prêt.
    pub fn reconnect(&mut self, device: Device) {
        self.paired = Some(device);
        self.wants_reconnect = true;
        self.keep_connected = true;
    }

    /// Prend le dernier bouton pressé sur le casque.
    pub fn take_headset(&mut self) -> Option<Headset> {
        self.headset.take()
    }

    /// Longueur de la trame en tête du tampon, si elle est complète.
    fn frame_length(&self) -> Option<usize> {
        let frame = &self.buffer[..self.length];
        match *frame.get(1)? {
            b'V' => Some(3),
            b'Q' if frame.get(2).copied()? != b'O' => Some(3),
            b'Q' => Some(5 + digits(frame.get(3..5)?)?),
            b'S' if frame.get(2).copied()? == b'E' => Some(4),
            b'S' => Some(4 + digits(frame.get(2..4)?)?),
            _ => Some(4),
        }
    }

    fn handle(&mut self, length: usize) {
        let frame = self.buffer;
        let frame = &frame[..length];
        match (frame[1], frame[2]) {
            // `CV1` (module simulé) ou `CV15` (vrai module : le « 5 » qui suit est ignoré).
            (b'V', _) => self.ready = true,
            (b'S', b'E') => self.scanning = false,
            (b'S', _) => {
                if let (Some(device), true) = (frame.get(4..).and_then(parse_device), self.count < MAX_DEVICES) {
                    self.devices[self.count] = device;
                    self.count += 1;
                }
            }
            // `CQI` (module simulé) ou `CQLOK` (vrai module) : aucun casque connecté.
            (b'Q', b'I' | b'L') => self.connected = None,
            (b'Q', b'O') => {
                self.connected = frame.get(5..).and_then(parse_device);
                // Un casque qui se connecte de lui-même devient l'appareil appairé, comme
                // après une connexion depuis le lecteur.
                if self.connected.is_some() {
                    self.paired = self.connected;
                }
            }
            // Le vrai module répond aussi à `CQ00` par des trames de 3 octets que le module
            // simulé n'envoie pas : lues comme « connecté à… », elles faisaient lire au-delà
            // de la trame (panique). Ignorées ; les traces `BT<` les montrent.
            (b'L' | b'H', b'O') => self.connection = Connection::Done,
            (b'L' | b'H', _) => self.connection = Connection::Failed,
            (b'T', _) => self.connected = None,
            (b'A', _) => self.headset = Some(Headset::Previous),
            (b'B', _) => self.headset = Some(Headset::Next),
            (b'C', _) => self.headset = Some(Headset::Play),
            (b'P', _) => self.headset = Some(Headset::Pause),
            _ => {}
        }
    }

    /// Lit ce que le module a envoyé, et demande régulièrement son état.
    pub fn poll(&mut self) {
        if !is_on() {
            return;
        }
        bluetooth::flush();
        // Version `etapes` : tout ce qui arrive part sur le port série (`BT<`), trame ou pas.
        let mut seen = [0u8; SEEN_BYTES];
        let mut seen_len = 0;
        while let Some(byte) = bluetooth::receive() {
            if seen_len == SEEN_BYTES {
                trace::bytes("BT<", &seen);
                seen_len = 0;
            }
            seen[seen_len] = byte;
            seen_len += 1;
            if self.length == 0 && byte != b'C' {
                continue;
            }
            self.buffer[self.length] = byte;
            self.length += 1;
            if let Some(length) = self.frame_length().filter(|length| *length <= self.length) {
                self.handle(length);
                self.length = 0;
            } else if self.length == BUFFER_BYTES {
                self.length = 0;
            }
        }
        trace::bytes("BT<", &seen[..seen_len]);
        let now = clock::now_ms();
        if self.connected.is_some() {
            self.last_connected = now;
        } else if self.keep_connected && !self.scanning && now.wrapping_sub(self.next_retry) as i32 >= 0 {
            // Casque éteint au démarrage, ou parti hors de portée : on le rappelle.
            self.wants_reconnect = true;
        }
        if let (true, true, Some(device)) = (self.ready, self.wants_reconnect, self.paired) {
            self.wants_reconnect = false;
            self.next_retry = now.wrapping_add(RETRY_MS);
            self.connection = Connection::Pending;
            send_to(RECONNECT_HEAD, &device.address);
        }
        if self.ready && self.wants_scan {
            self.wants_scan = false;
            send(SCAN);
        }
        if self.ready && now.wrapping_sub(self.next_status) as i32 >= 0 {
            self.next_status = now + STATUS_EVERY_MS;
            send(STATUS);
        }
    }
}

/// Octets reçus regroupés par ligne de trace.
const SEEN_BYTES: usize = 48;

/// Envoie une trame faite d'un en-tête et d'une adresse, d'un seul tenant : la file d'envoi
/// espace les trames, et une adresse partie à part arrivait seule au module.
fn send_to(head: &[u8], address: &[u8; ADDRESS_BYTES]) {
    let mut frame = [0u8; 4 + ADDRESS_BYTES];
    frame[..head.len()].copy_from_slice(head);
    frame[head.len()..head.len() + ADDRESS_BYTES].copy_from_slice(address);
    send(&frame[..head.len() + ADDRESS_BYTES]);
}

/// Envoie une trame au module ; en version `etapes`, elle part aussi sur le port série (`BT>`).
fn send(frame: &[u8]) {
    trace::bytes("BT>", frame);
    bluetooth::send(frame);
}
