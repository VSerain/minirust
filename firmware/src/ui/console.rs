//! Commandes reçues sur le port série USB (version `etapes`) : piloter et inspecter le lecteur
//! depuis un PC, sans toucher aux boutons.
//!
//! Une commande par ligne, réponse précédée de `= ` :
//! - `aide` : la liste des commandes ;
//! - `touche NOM [MS|long]` : tient un bouton (`play`, `menu`, `retour`, `plus`, `moins`,
//!   `marche`), 120 ms par défaut, 800 ms pour `long` ;
//! - `etat` : volume, lecture, piste, position, écran, titre ;
//! - `lire ADRESSE [MOTS]` : mots de 32 bits en hexadécimal (mémoire ou registres) ;
//! - `ecrire ADRESSE VALEUR` : écrit un mot de 32 bits ;
//!
//! Adresses et valeurs de `lire` et `ecrire` sont en hexadécimal, avec ou sans `0x` : en
//! décimal par défaut, `lire 40180030` visait 0x0265193E et le lecteur plantait (faute de bus).
//! - `vitesse 96|232` : fréquence du cœur pendant la lecture ;
//! - `charger CODE DONNEES CRC` : reçoit un firmware en octets bruts et le lance à la place de
//!   celui-ci, sans rien écrire en flash (`tools/usb_load.py` s'en charge).
//!
//! Une adresse qui n'existe pas fait une faute, comme sur le lecteur lui-même.
use crate::ui::context::Context;
use minirust_sdk::keys::{self, Key};
use minirust_sdk::{clock, core1, reg, reload, usb};

const LINE_BYTES: usize = 96;
const CLICK_MS: u32 = 120;
const LONG_MS: u32 = 800;
const MAX_WORDS: u32 = 64;
const WORDS_PER_LINE: u32 = 8;
/// Zone d'attente d'un firmware reçu : la RAM du cœur 1, arrêté pour l'occasion.
const STAGING: u32 = core1::CODE;
/// Tailles acceptées : le code tient dans sa zone (`firmware/link.x`), les données aussi.
const MAX_CODE: u32 = 0x29000;
const MAX_DATA: u32 = 0x10000;
/// Sans rien recevoir pendant ce temps, le chargement est abandonné.
const LOAD_IDLE_MS: u32 = 3000;
const FLUSH_MS: u32 = 300;

static mut INPUT: [u8; LINE_BYTES] = [0; LINE_BYTES];
static mut INPUT_LEN: usize = 0;
/// Le bonjour est parti : une fois par démarrage, dès qu'un PC ouvre le port.
static mut GREETED: bool = false;

/// Une ligne de réponse en cours de construction.
struct Reply {
    text: [u8; 200],
    len: usize,
}

impl Reply {
    fn new() -> Reply {
        let mut reply = Reply { text: [0; 200], len: 0 };
        reply.push(b"= ");
        reply
    }

    fn push(&mut self, bytes: &[u8]) -> &mut Reply {
        for b in bytes {
            if self.len < self.text.len() - 2 {
                self.text[self.len] = *b;
                self.len += 1;
            }
        }
        self
    }

    fn decimal(&mut self, value: u32) -> &mut Reply {
        let mut digits = [0u8; 10];
        let (mut n, mut used) = (value, 0);
        loop {
            digits[used] = b'0' + (n % 10) as u8;
            used += 1;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        digits[..used].reverse();
        self.push(&digits[..used])
    }

    fn hex(&mut self, value: u32) -> &mut Reply {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let mut text = [0u8; 8];
        for (i, c) in text.iter_mut().enumerate() {
            *c = DIGITS[(value >> (28 - 4 * i) & 0xF) as usize];
        }
        self.push(&text)
    }

    /// Un texte du lecteur (UTF-16), écrit en UTF-8.
    fn text16(&mut self, text: &[u16]) -> &mut Reply {
        for c in char::decode_utf16(text.iter().copied()) {
            let mut buffer = [0u8; 4];
            self.push(c.unwrap_or('?').encode_utf8(&mut buffer).as_bytes());
        }
        self
    }

    fn send(&mut self) {
        self.text[self.len] = b'\r';
        self.text[self.len + 1] = b'\n';
        usb::write(&self.text[..self.len + 2]);
    }
}

/// Lit ce que le PC a envoyé et exécute chaque ligne complète.
/// Dernier passage de la boucle principale dans `poll`, en ms.
static LOOP_MS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// Prochain relevé de `watch_stuck_loop`, en ms.
static STUCK_REPORT_MS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// Boucle absente depuis plus longtemps : on dit où le code est coincé, quatre fois par seconde.
const STUCK_MS: u32 = 300;
const STUCK_EVERY_MS: u32 = 250;

/// Sous interruption, toutes les 10 ms (`clock::watch_ticks`) : si la boucle principale ne
/// passe plus, envoie le PC et le LR du code interrompu sur le port (réponse `coince`), en
/// servant l'USB d'ici. Sur le vrai lecteur, un lecteur figé laissait sinon le PC sans rien.
pub fn watch_stuck_loop(pc: u32, lr: u32) {
    use core::sync::atomic::Ordering::Relaxed;
    let now = clock::now_ms();
    let away = now.wrapping_sub(LOOP_MS.load(Relaxed));
    if LOOP_MS.load(Relaxed) == 0 || away < STUCK_MS || (now.wrapping_sub(STUCK_REPORT_MS.load(Relaxed)) as i32) < 0 {
        return;
    }
    STUCK_REPORT_MS.store(now.wrapping_add(STUCK_EVERY_MS), Relaxed);
    Reply::new().push(b"coince pc ").hex(pc).push(b" lr ").hex(lr).push(b" depuis ").decimal(away).push(b" ms").send();
    usb::poll();
}

/// Compteurs du cœur 1 au `charge` précédent : cycles, travail, trames (et fréquence).
/// Ses cycles (SysTick, ~348 millions par seconde sur le vrai lecteur) font le tour de
/// 32 bits en ~12 s : deux `charge` doivent être plus rapprochés.
static mut LAST_LOAD: [u32; 4] = [0; 4];

/// Pile du cœur 0 (`link.x`) : du bas, où elle déborderait sur la fin du code, au haut.
const STACK_BOTTOM: u32 = 0x0307_9000;
const STACK_TOP: u32 = 0x0308_3000;
const STACK_PAINT: u32 = 0x5049_4C45;
/// Marge laissée sous la pile courante pendant le marquage.
const PAINT_MARGIN: u32 = 512;

/// Marque la pile libre, pour mesurer ensuite jusqu'où elle est descendue (`pile`).
pub fn paint_stack() {
    let sp: u32;
    unsafe { core::arch::asm!("mov {}, sp", out(reg) sp) };
    let mut at = STACK_BOTTOM;
    while at < sp - PAINT_MARGIN {
        unsafe { core::ptr::write_volatile(at as *mut u32, STACK_PAINT) };
        at += 4;
    }
}

/// Plus grande profondeur de pile atteinte depuis le démarrage, en octets.
pub fn stack_used() -> u32 {
    let mut at = STACK_BOTTOM;
    while at < STACK_TOP && unsafe { core::ptr::read_volatile(at as *const u32) } == STACK_PAINT {
        at += 4;
    }
    STACK_TOP - at
}

pub fn poll(ctx: &mut Context) {
    LOOP_MS.store(clock::now_ms(), core::sync::atomic::Ordering::Relaxed);
    let greeted = unsafe { &mut *core::ptr::addr_of_mut!(GREETED) };
    if !*greeted && usb::connected() {
        *greeted = true;
        // Le temps depuis le démarrage montre qu'un firmware chargé par `charger` a bien pris.
        Reply::new().push(b"console prete, demarre depuis ").decimal(clock::now_ms()).push(b" ms, voir aide").send();
        let (config2, config4) = usb::hardware();
        Reply::new().push(b"usb GHWCFG2 ").hex(config2).push(b" GHWCFG4 ").hex(config4).send();
    }
    let mut bytes = [0u8; 64];
    let count = usb::read(&mut bytes);
    let (input, len) = unsafe { (&mut *core::ptr::addr_of_mut!(INPUT), &mut *core::ptr::addr_of_mut!(INPUT_LEN)) };
    for &b in &bytes[..count] {
        if b == b'\n' || b == b'\r' {
            if *len > 0 {
                let mut line = [0u8; LINE_BYTES];
                line[..*len].copy_from_slice(&input[..*len]);
                let n = *len;
                *len = 0;
                run(ctx, &line[..n]);
            }
        } else if *len < LINE_BYTES {
            input[*len] = b;
            *len += 1;
        }
    }
}

fn number(word: &[u8]) -> Option<u32> {
    let (digits, radix) = match word {
        [b'0', b'x' | b'X', rest @ ..] => (rest, 16),
        _ => (word, 10),
    };
    if digits.is_empty() {
        return None;
    }
    digits.iter().try_fold(0u32, |n, c| Some(n.checked_mul(radix)?.checked_add((*c as char).to_digit(radix)?)?))
}

/// Une adresse ou une valeur de registre : toujours en hexadécimal.
fn hex(word: &[u8]) -> Option<u32> {
    let digits = match word {
        [b'0', b'x' | b'X', rest @ ..] => rest,
        _ => word,
    };
    if digits.is_empty() || digits.len() > 8 {
        return None;
    }
    digits.iter().try_fold(0u32, |n, c| Some(n << 4 | (*c as char).to_digit(16)?))
}

fn key(name: &[u8]) -> Option<Key> {
    Some(match name {
        b"play" => Key::Play,
        b"menu" => Key::Menu,
        b"retour" => Key::Back,
        b"plus" => Key::Plus,
        b"moins" => Key::Minus,
        b"marche" => Key::Power,
        _ => return None,
    })
}

fn run(ctx: &mut Context, line: &[u8]) {
    let mut words = line.split(|b| *b == b' ').filter(|w| !w.is_empty());
    let command = words.next().unwrap_or(b"");
    let (first, second) = (words.next(), words.next());
    let mut reply = Reply::new();
    match command {
        b"aide" => {
            reply.push(b"aide | touche play|menu|retour|plus|moins|marche [ms|long] | etat | vitesse 96|232 | lire ADRESSE [MOTS] | ecrire ADRESSE VALEUR | capture | bt [on|off|scan|reco|tx TRAME] | ecran [garde|normal] | pile | charge | coeur1 wav|mp3|flac on|off | ecritest");
        }
        b"touche" => match first.and_then(key) {
            Some(k) => {
                let ms = match second {
                    Some(b"long") => LONG_MS,
                    Some(w) => number(w).unwrap_or(CLICK_MS),
                    None => CLICK_MS,
                };
                keys::hold(k, ms);
                reply.push(b"touche tenue ").decimal(ms).push(b" ms");
            }
            None => {
                reply.push(b"touche inconnue");
            }
        },
        b"etat" => state(ctx, &mut reply),
        // Charge du cœur 1 depuis le `charge` précédent : part du temps passé à décoder et
        // traiter, et cycles par seconde de son (la fréquence que le décodage demande).
        b"charge" => {
            use crate::engine::codecs::core1_api as api;
            let now = [api::get(api::W_NOW_CYCLES), api::get(api::W_WORK_CYCLES), api::get(api::W_FRAMES), api::get(api::W_HERTZ)];
            let last = unsafe { &mut *core::ptr::addr_of_mut!(LAST_LOAD) };
            let (total, work, frames) = (now[0].wrapping_sub(last[0]), now[1].wrapping_sub(last[1]), now[2].wrapping_sub(last[2]));
            let restarted = now[2] < last[2];
            *last = now;
            // Le cœur 1 est rechargé à chaque morceau : ses compteurs repartent de zéro.
            if restarted {
                reply.push(b"charge : nouveau morceau depuis le dernier releve, refaire `charge`");
                return reply.send();
            }
            let permille = if total == 0 { 0 } else { (work as u64 * 1000 / total as u64) as u32 };
            let per_second = if frames == 0 { 0 } else { (work as u64 * now[3] as u64 / frames as u64 / 1000) as u32 };
            reply.push(b"charge coeur 1 : ").decimal(permille / 10).push(b",").decimal(permille % 10).push(b" % sur ").decimal(total / 1000).push(b" k cycles, ").decimal(per_second).push(b" k cycles par seconde de son, ").decimal(frames).push(b" trames, reveils mailbox ").decimal(api::get(api::W_WAKES_MAILBOX)).push(b" manques ").decimal(api::get(api::W_WAKES_TICK)).push(b" a vide ").decimal(api::get(api::W_WAKES_IDLE));
        }
        b"pile" => {
            reply.push(b"pile : au plus ").decimal(stack_used()).push(b" octets sur ").decimal(STACK_TOP - STACK_BOTTOM);
        }
        // Garde l'écran allumé pendant un diagnostic (`ecran garde`), ou rend sa mise en veille.
        // Ouvre l'écran USB (choix du mode, puis disque) au prochain passage sur l'accueil.
        // Lance un fichier : `joue S /Album/titre.flac` (carte) ou `joue I ...` (mémoire interne).
        // Pour mesurer la charge des cœurs format par format.
        b"joue" => {
            let drive = match first {
                Some(b"S") => Some(crate::engine::storage::drives::Drive::Card),
                Some(b"I") => Some(crate::engine::storage::drives::Drive::Internal),
                _ => None,
            };
            // Le chemin est le reste de la ligne, espaces compris.
            let path = line.splitn(3, |b| *b == b' ').nth(2).unwrap_or(b"");
            let track = drive.and_then(|drive| {
                let volume = ctx.drives.volume(drive)?;
                let root = volume.root();
                crate::engine::library::m3u::resolve(volume, drive, root, path)
            });
            match track {
                Some(track) => {
                    ctx.player.clear_queue();
                    ctx.player.enqueue(track);
                    ctx.player.play_queue(&mut ctx.drives, &mut ctx.settings, crate::engine::storage::settings::Origin::Folder, 0);
                    reply.push(b"joue");
                }
                None => {
                    reply.push(b"joue S|I /chemin : introuvable");
                }
            }
        }
        // Préréglage d'égaliseur (numéro du menu), appliqué tout de suite.
        b"eg" => match first.and_then(number) {
            Some(preset) => {
                ctx.settings.set(crate::engine::storage::settings::Choice::Equalizer, preset as usize);
                ctx.player.apply_choice(crate::engine::storage::settings::Choice::Equalizer, &ctx.settings);
                reply.push(b"eg ").decimal(preset);
            }
            None => {
                reply.push(b"eg N");
            }
        },
        // Confie un format à notre programme du cœur 1 (`firmware/core1`) : `coeur1 wav|mp3|flac on|off`.
        b"coeur1" => {
            use crate::engine::codecs::{format::Format, modules};
            let format = match first {
                Some(b"wav") => Some(Format::Wav),
                Some(b"mp3") => Some(Format::Mp3),
                Some(b"flac") => Some(Format::Flac),
                _ => None,
            };
            match format {
                Some(format) => {
                    modules::set_ours(format, second == Some(b"on"));
                    reply.push(b"coeur1 ").push(first.unwrap_or(b"")).push(if modules::is_ours(format) { b" notre programme" } else { b" origine" });
                }
                None => {
                    reply.push(b"coeur1 wav|mp3|flac on|off");
                }
            }
        }
        // Écrit puis relit des motifs dans les secteurs d'essai de nos données (jamais dans les
        // volumes), par 1, 2, 8 et 64 secteurs d'une commande, cœur à 232 MHz comme en session
        // disque. Rend pour chaque taille : erreurs d'écriture, secteurs faux, durée (µs).
        b"ecritest" => {
            use crate::engine::storage::layout;
            use minirust_sdk::mmc::{self, Host, EMMC, SECTOR};
            if !layout::private_ok() {
                reply.push(b"ecritest : zone privee inconnue");
            } else {
                // Comme le PC pendant une copie : des lectures de 8 secteurs (CMD18) intercalées
                // entre des écritures d'un secteur (CMD24) et de 8 (CMD25), sur 40 tours.
                let buffer = unsafe { core::slice::from_raw_parts_mut(crate::engine::playback::ring::scratch(), 16 * SECTOR) };
                let (written, read) = buffer.split_at_mut(8 * SECTOR);
                let host = Host { base: EMMC };
                let first = layout::private_base() + layout::TEST_FIRST;
                clock::set_core_clock(&minirust_sdk::board::CLOCK_232_MHZ);
                let (mut failures, mut wrong, mut slowest, mut first_failure) = (0u32, 0u32, 0u32, None);
                for round in 0..40u32 {
                    let count = if round % 2 == 0 { 1 } else { 8 };
                    let at = first + (round * 8) % (layout::TEST_SECTORS - 8);
                    let _ = host.read_blocks(first + layout::TEST_SECTORS - 8, read);
                    let seed = clock::now_us() ^ round;
                    for (i, byte) in written[..count * SECTOR].iter_mut().enumerate() {
                        *byte = (seed.wrapping_mul(2_654_435_761).wrapping_add(i as u32 * 7)) as u8 ^ (i >> 9) as u8;
                    }
                    let started = clock::now_us();
                    let result = host.write_blocks(at, &written[..count * SECTOR]);
                    slowest = slowest.max(clock::now_us().wrapping_sub(started));
                    if result.is_err() {
                        failures += 1;
                        first_failure.get_or_insert((round, mmc::last_failure().map_or(0, |(index, _)| index), mmc::last_write_state()));
                        continue;
                    }
                    let _ = host.read_blocks(at, &mut read[..count * SECTOR]);
                    if read[..count * SECTOR] != written[..count * SECTOR] {
                        wrong += 1;
                    }
                }
                reply.push(b"ecritest 40 tours : echecs ").decimal(failures).push(b" faux ").decimal(wrong).push(b" pire ").decimal(slowest).push(b" us");
                if let Some((round, index, [status, interrupts, words])) = first_failure {
                    reply.push(b" | 1er echec tour ").decimal(round).push(b" cmd ").hex(index).push(b" STATUS ").hex(status).push(b" RINTSTS ").hex(interrupts).push(b" mots ").decimal(words);
                }
                // La lecture garde ses 232 MHz ; sinon, retour à la vitesse de repos.
                if minirust_sdk::mmc::internal_is_sd_nand() && !(ctx.player.is_active() && !ctx.player.is_paused()) {
                    clock::set_core_clock(&minirust_sdk::board::CLOCK_96_MHZ);
                }
            }
        }
        b"disque" => {
            if first == Some(b"stats") {
                // Où passe le temps des transferts (µs) : lecture du support / commandes READ,
                // écriture du support / commandes WRITE.
                let t = usb::storage::stats();
                reply.push(b"lu ").decimal(t.read_bytes).push(b" o support ").decimal(t.media_read_us).push(b" us total ").decimal(t.read_us);
                reply.push(b" us ecrit ").decimal(t.write_bytes).push(b" o support ").decimal(t.media_write_us).push(b" us total ").decimal(t.write_us).push(b" us");
                reply.push(b" fifo ").decimal(t.fifo_us).push(b" us envois ").decimal(t.transfers);
            } else {
                ctx.request_usb();
                reply.push(b"disque demande");
            }
        }
        b"ecran" => {
            match first {
                Some(b"garde") => ctx.keep_screen_on(true),
                Some(b"normal") => ctx.keep_screen_on(false),
                _ => {}
            }
            reply.push(b"ecran ").decimal(ctx.screen_on() as u32);
        }
        // Bluetooth sans passer par les menus : les échanges avec le module partent sur le
        // port (`BT>` et `BT<`).
        b"bt" => {
            match first {
                Some(b"on") => ctx.bluetooth.power(true),
                Some(b"off") => ctx.bluetooth.power(false),
                // Trame brute vers le module, terminée par un octet nul comme les nôtres :
                // pour essayer des commandes sur le vrai module (`bt tx CC00`).
                Some(b"tx") => {
                    if let Some(frame) = second {
                        let mut bytes = [0u8; 16];
                        let n = frame.len().min(bytes.len() - 1);
                        bytes[..n].copy_from_slice(&frame[..n]);
                        crate::engine::trace::bytes("BT>", &bytes[..n + 1]);
                        minirust_sdk::bluetooth::send(&bytes[..n + 1]);
                    }
                }
                Some(b"calme") => ctx.bluetooth.quiet_for(10_000),
                Some(b"reco") => {
                    ctx.bluetooth.power(true);
                    if let Some(paired) = ctx.settings.paired {
                        ctx.bluetooth.reconnect(crate::engine::bluetooth::Device { address: paired.address, name: paired.name });
                    }
                }
                Some(b"scan") => {
                    ctx.bluetooth.power(true);
                    ctx.bluetooth.scan();
                }
                _ => {}
            }
            reply.push(b"bt ").decimal(ctx.bluetooth.is_on() as u32).push(b" trouves ").decimal(ctx.bluetooth.devices().len() as u32);
            reply.push(b" connecte ").decimal(ctx.bluetooth.connected().is_some() as u32);
        }
        // La réponse vient de l'écran lui-même (`ui::render::capture`), au tour suivant.
        b"capture" if ctx.request_capture() => return,
        b"capture" => {
            reply.push(b"capture : cet ecran n'est pas encore sur le moteur de rendu");
        }
        b"vitesse" => {
            let slow = first == Some(b"96");
            crate::engine::playback::player::force_slow_playback(slow, ctx.player.is_active());
            reply.push(b"coeur ").decimal(minirust_sdk::clock::core_hz() / 1_000_000).push(b" MHz");
        }
        b"lire" => match first.and_then(hex) {
            Some(address) => {
                let count = second.and_then(number).unwrap_or(1).clamp(1, MAX_WORDS);
                for i in 0..count {
                    if i > 0 && i % WORDS_PER_LINE == 0 {
                        reply.send();
                        reply = Reply::new();
                    }
                    if i % WORDS_PER_LINE == 0 {
                        reply.hex(address + 4 * i).push(b":");
                    }
                    reply.push(b" ").hex(reg::read(address + 4 * i));
                }
            }
            None => {
                reply.push(b"adresse ?");
            }
        },
        b"charger" => {
            match [first, second, words.next()].map(|w| w.and_then(number)) {
                [Some(code), Some(data), Some(crc)] if code % 4 == 0 && data % 4 == 0 && code <= MAX_CODE && data <= MAX_DATA => {
                    load(ctx, code, data, crc);
                    reply.push(b"chargement abandonne");
                }
                _ => {
                    reply.push(b"charger CODE DONNEES CRC (octets multiples de 4)");
                }
            }
        }
        b"ecrire" => match (first.and_then(hex), second.and_then(hex)) {
            (Some(address), Some(value)) => {
                reg::write(address, value);
                reply.hex(address).push(b" <- ").hex(value);
            }
            _ => {
                reply.push(b"ecrire ADRESSE VALEUR");
            }
        },
        _ => {
            reply.push(b"commande inconnue, voir aide");
        }
    }
    reply.send();
}

/// Reçoit `code + data` octets dans la zone d'attente, les vérifie et y saute. Ne revient
/// qu'en cas d'échec, après l'avoir dit.
fn load(ctx: &mut Context, code: u32, data: u32, crc: u32) {
    ctx.player.stop();
    core1::hold();
    let total = (code + data) as usize;
    let staging = unsafe { core::slice::from_raw_parts_mut(STAGING as *mut u8, total) };
    Reply::new().push(b"pret ").decimal(total as u32).send();
    let mut received = 0;
    let mut last = clock::now_ms();
    let mut chunk = [0u8; 512];
    while received < total && clock::now_ms().wrapping_sub(last) < LOAD_IDLE_MS {
        usb::poll();
        let count = usb::read(&mut chunk[..(total - received).min(512)]);
        if count > 0 {
            staging[received..received + count].copy_from_slice(&chunk[..count]);
            received += count;
            last = clock::now_ms();
        }
    }
    if received < total {
        Reply::new().push(b"recu ").decimal(received as u32).push(b" sur ").decimal(total as u32).send();
        return;
    }
    let got = reload::crc32(staging, 0);
    if got != crc {
        Reply::new().push(b"crc faux ").hex(got).send();
        return;
    }
    Reply::new().push(b"crc ok, redemarrage").send();
    let start = clock::now_ms();
    while usb::pending() > 0 && clock::now_ms().wrapping_sub(start) < FLUSH_MS {
        usb::poll();
    }
    unsafe { reload::jump(STAGING, code, data) }
}

fn state(ctx: &mut Context, reply: &mut Reply) {
    let (index, count) = ctx.player.counter();
    reply.push(b"volume ").decimal(ctx.settings.volume as u32);
    reply.push(b" ecran ").decimal(ctx.screen_on() as u32);
    reply.push(b" lecture ").decimal(ctx.player.is_active() as u32);
    reply.push(b" pause ").decimal(ctx.player.is_paused() as u32);
    if let Some(stream) = ctx.player.stream() {
        reply.push(b" piste ").decimal(index).push(b"/").decimal(count);
        reply.push(b" position ").decimal(stream.position_ms()).push(b"/").decimal(stream.duration_ms());
        reply.push(b" titre ").text16(ctx.player.tags().title.as_slice());
    }
}
