//! Dialogue avec le module Bluetooth : recherche, connexion, état.
//!
//! Tout passe par des trames ASCII commençant par `C`, voir `docs/HARDWARE_API.md`. `poll`
//! s'appelle en boucle, sans jamais attendre.
use crate::engine::trace;
use crate::resources::texts::Label;
use core::sync::atomic::{AtomicBool, Ordering};
use echo_sdk::{bluetooth, clock};

pub const MAX_DEVICES: usize = 8;
const ADDRESS_BYTES: usize = 6;
const BUFFER_BYTES: usize = 96;
const STATUS_EVERY_MS: u32 = 1000;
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

/// Ce que le module croit de la lecture côté casque (AVRCP), comme l'origine le suit
/// (`0x0301C824`) : on ne lui redit pas ce qu'il sait déjà.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Remote {
    Unknown,
    Paused,
    Playing,
}

/// Lecture et pause vers le module : « C », 0x86 ou 0x87, « 00 », 0. Relevées dans le code de
/// l'origine (overlays 27 et 33), envoyées seulement si le module s'est annoncé par `CV15`.
/// Sans elles, sur le vrai lecteur, un morceau lancé depuis le lecteur restait muet dans le
/// casque jusqu'à un appui sur sa touche lecture. Le module simulé, qui dit `CV1`, ne les
/// faisait jamais apparaître.
const PLAY: &[u8] = &[b'C', 0x86, b'0', b'0', 0];
const PAUSE: &[u8] = &[b'C', 0x87, b'0', b'0', 0];

pub struct Bluetooth {
    ready: bool,
    /// Le module s'est annoncé par `CV15` : il comprend lecture et pause (`PLAY`, `PAUSE`).
    playback_commands: bool,
    /// La trame précédente était `CV1` : un « 5 » qui suit en fait `CV15`.
    after_version: bool,
    remote: Remote,
    wants_scan: bool,
    scanning: bool,
    devices: [Device; MAX_DEVICES],
    count: usize,
    connection: Connection,
    connected: Option<Device>,
    /// Dernier appareil connecté, gardé pour « appareils appairés ».
    paired: Option<Device>,
    wants_reconnect: bool,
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
            playback_commands: false,
            after_version: false,
            remote: Remote::Unknown,
            wants_scan: false,
            scanning: false,
            devices: [NO_DEVICE; MAX_DEVICES],
            count: 0,
            connection: Connection::None,
            connected: None,
            paired: None,
            wants_reconnect: false,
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
    }

    /// Lance une recherche, dès que le module est prêt.
    pub fn scan(&mut self) {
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
        send_to(CONNECT_HEAD, &device.address);
    }

    /// Dit au module que la lecture part ou s'arrête, s'il ne le sait pas déjà.
    pub fn playing(&mut self, playing: bool) {
        let wanted = if playing { Remote::Playing } else { Remote::Paused };
        if !self.playback_commands || self.remote == wanted {
            return;
        }
        self.remote = wanted;
        send(if playing { PLAY } else { PAUSE });
    }

    /// Nouvelle connexion : le module ne sait plus rien de la lecture.
    pub fn forget_playback(&mut self) {
        self.remote = Remote::Unknown;
    }

    pub fn disconnect(&mut self) {
        send(DISCONNECT);
    }

    /// Rappelle un appareil déjà connecté, dès que le module est prêt.
    pub fn reconnect(&mut self, device: Device) {
        self.paired = Some(device);
        self.wants_reconnect = true;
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
        self.after_version = false;
        let frame = self.buffer;
        let frame = &frame[..length];
        match (frame[1], frame[2]) {
            // `CV1` ; le vrai module y ajoute « 5 » (`CV15`), lu juste après (`poll`).
            (b'V', _) => {
                self.ready = true;
                self.playback_commands = false;
                self.after_version = true;
                return;
            }
            (b'S', b'E') => self.scanning = false,
            (b'S', _) => {
                if let (Some(device), true) = (frame.get(4..).and_then(parse_device), self.count < MAX_DEVICES) {
                    self.devices[self.count] = device;
                    self.count += 1;
                }
            }
            (b'Q', b'I') => self.connected = None,
            (b'Q', b'O') => self.connected = frame.get(5..).and_then(parse_device),
            // Le vrai module répond aussi à `CQ00` par des trames de 3 octets que le module
            // simulé n'envoie pas : lues comme « connecté à… », elles faisaient lire au-delà
            // de la trame (panique). Ignorées ; les traces `BT<` les montrent.
            (b'L' | b'H', b'O') => self.connection = Connection::Done,
            (b'L' | b'H', _) => self.connection = Connection::Failed,
            (b'T', _) => self.connected = None,
            (b'A', _) => self.headset = Some(Headset::Previous),
            (b'B', _) => self.headset = Some(Headset::Next),
            (b'C', _) => {
                self.remote = Remote::Playing;
                self.headset = Some(Headset::Play);
            }
            (b'P', _) => {
                self.remote = Remote::Paused;
                self.headset = Some(Headset::Pause);
            }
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
                if core::mem::take(&mut self.after_version) && byte == b'5' {
                    self.playback_commands = true;
                }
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
        if let (true, true, Some(device)) = (self.ready, self.wants_reconnect, self.paired) {
            self.wants_reconnect = false;
            self.connection = Connection::Pending;
            send_to(RECONNECT_HEAD, &device.address);
        }
        if self.ready && self.wants_scan {
            self.wants_scan = false;
            send(SCAN);
        }
        let now = clock::now_ms();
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
