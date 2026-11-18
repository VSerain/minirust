//! Commandes reçues sur le port série USB (version `etapes`) : piloter et inspecter le lecteur
//! depuis un PC, sans toucher aux boutons.
//!
//! Une commande par ligne, réponse précédée de `= ` :
//! - `aide` : la liste des commandes ;
//! - `touche NOM [MS|long]` : tient un bouton (`play`, `menu`, `retour`, `plus`, `moins`,
//!   `marche`), 120 ms par défaut, 800 ms pour `long` ;
//! - `etat` : volume, lecture, piste, position, écran, titre ;
//! - `lire ADRESSE [MOTS]` : mots de 32 bits en hexadécimal (mémoire ou registres) ;
//! - `ecrire ADRESSE VALEUR` : écrit un mot de 32 bits.
//!
//! Une adresse qui n'existe pas fait une faute, comme sur le lecteur lui-même.
use crate::ui::context::Context;
use echo_sdk::keys::{self, Key};
use echo_sdk::{reg, usb};

const LINE_BYTES: usize = 96;
const CLICK_MS: u32 = 120;
const LONG_MS: u32 = 800;
const MAX_WORDS: u32 = 64;
const WORDS_PER_LINE: u32 = 8;

static mut INPUT: [u8; LINE_BYTES] = [0; LINE_BYTES];
static mut INPUT_LEN: usize = 0;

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
pub fn poll(ctx: &mut Context) {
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
            reply.push(b"aide | touche play|menu|retour|plus|moins|marche [ms|long] | etat | lire ADRESSE [MOTS] | ecrire ADRESSE VALEUR");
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
        b"lire" => match first.and_then(number) {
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
        b"ecrire" => match (first.and_then(number), second.and_then(number)) {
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
