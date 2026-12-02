//! Câble USB branché : choix du mode, puis le lecteur se présente au PC comme un disque
//! (stockage de masse, `minirust_sdk::usb::storage`), jusqu'au débranchement ou à l'éjection.
//!
//! Pendant ce temps, seul le PC touche aux supports : la musique est arrêtée, et rien d'autre
//! ne lit ni n'écrit les volumes. Ensuite, ils sont relus (le PC a pu tout changer).
use crate::resources::{Image, Text};
use crate::ui::components::{background, dialog, text};
use crate::ui::context::Context;
use crate::ui::theme;
use minirust_sdk::display::WIDTH;
use minirust_sdk::keys::Key;
use minirust_sdk::{clock, usb};

const CONNECTED: Text = Text(219);
const EJECT_FIRST: Text = Text(220);
const OPTIONS: Text = Text(221);
const FILES: Text = Text(222);
const AUDIO: Text = Text(223);
const TITLE_Y: u16 = 66;
const DETAIL_Y: u16 = 90;
/// Compteur des données reçues du PC, sous le message.
const COUNTER_Y: u16 = 124;
const COUNTER_WIDTH: u16 = 220;
const COUNTER_HEIGHT: u16 = 20;
const COUNTER_EVERY_MS: u32 = 1000;

/// Demande le mode. Renvoie faux si le câble ne sert qu'à charger.
fn choose_mode(ctx: &mut Context) -> bool {
    let (question, files, audio) = (ctx.text(OPTIONS), ctx.text(FILES), ctx.text(AUDIO));
    let mut files_selected = true;
    loop {
        dialog::draw_question(&mut ctx.pack, question.as_slice(), files.as_slice(), audio.as_slice(), files_selected);
        loop {
            if !usb::cable() {
                return false;
            }
            match ctx.key() {
                Some(Key::Plus | Key::Minus) => {
                    files_selected = !files_selected;
                    break;
                }
                Some(Key::Play) => return true,
                Some(Key::Back) => return false,
                _ => {}
            }
        }
    }
}

/// À appeler quand le câble vient d'être branché.
pub fn run(ctx: &mut Context) {
    if !choose_mode(ctx) {
        return;
    }
    serve_files(ctx);
}

/// Temps passé à ne servir que l'USB entre deux tours des tâches : le transfert va plus vite.
const USB_ONLY_MS: u32 = 20;

/// Le lecteur est un disque pour le PC, jusqu'au débranchement ou à l'éjection de tous ses
/// supports.
fn serve_files(ctx: &mut Context) {
    ctx.player.stop();
    background::draw(&mut ctx.pack, Image::ListBackground);
    let (title, detail) = (ctx.text(CONNECTED), ctx.text(EJECT_FIRST));
    let color = theme::palette().text;
    text::draw_centered(0, WIDTH, TITLE_Y, title.as_slice(), color);
    text::draw_centered(0, WIDTH, DETAIL_Y, detail.as_slice(), color);
    let luns = ctx.drives.usb_luns();
    // Version `etapes` : le port série laisse la place au disque le temps de la session (le
    // contrôleur ne peut pas présenter les deux), et revient ensuite.
    usb::present(usb::Mode::Storage);
    // L'anneau du son, libre pendant la session (musique arrêtée), sert de tampon au disque,
    // comme il sert déjà au scan de la médiathèque.
    let buffer = unsafe { core::slice::from_raw_parts_mut(crate::engine::playback::ring::scratch(), crate::engine::playback::ring::CAPACITY_BYTES) };
    usb::storage::attach(luns, buffer);
    // Musique arrêtée, le cœur est redescendu à 96 MHz : la FIFO USB s'y remplissait à
    // 3,5 Mo/s, et c'était le frein (vrai lecteur). Pleine vitesse le temps de la session.
    let fast = minirust_sdk::mmc::internal_is_sd_nand();
    if fast {
        clock::set_core_clock(&minirust_sdk::board::CLOCK_232_MHZ);
    }
    ctx.stay_awake(true);
    let mut counter = Counter::new();
    counter.draw(0);
    while usb::cable() && !usb::storage::all_ejected() {
        let started = clock::now_ms();
        while clock::now_ms().wrapping_sub(started) < USB_ONLY_MS {
            usb::poll();
        }
        counter.update();
        // Une copie peut durer : ni veille ni extinction automatique pendant ce temps.
        ctx.note_activity();
        ctx.gesture();
    }
    usb::storage::detach();
    if fast {
        clock::set_core_clock(&minirust_sdk::board::CLOCK_96_MHZ);
    }
    // Câble retiré, le pilote s'est arrêté : la console repartira au prochain branchement.
    if cfg!(feature = "etapes") && usb::cable() {
        usb::present(usb::Mode::Serial);
    }
    ctx.stay_awake(false);
    ctx.storage_changed();
}

/// Ce que le PC a écrit pendant la session, et à quelle vitesse, redessiné chaque seconde.
///
/// Le fond du compteur est un aplat : redessiner l'image de fond relirait la mémoire
/// pendant que le PC y écrit.
struct Counter {
    /// Dernier relevé du pilote (compteur sur 32 bits qui fait le tour à 4 Go).
    last: u32,
    total: u64,
    /// Total au dernier dessin, et quand.
    drawn: u64,
    drawn_at: u32,
}

impl Counter {
    fn new() -> Self {
        Counter { last: usb::storage::stats().write_bytes, total: 0, drawn: 0, drawn_at: clock::now_ms() }
    }

    fn update(&mut self) {
        let now_bytes = usb::storage::stats().write_bytes;
        self.total += now_bytes.wrapping_sub(self.last) as u64;
        self.last = now_bytes;
        let elapsed = clock::now_ms().wrapping_sub(self.drawn_at);
        if elapsed < COUNTER_EVERY_MS {
            return;
        }
        let rate = (self.total - self.drawn) * 1000 / elapsed as u64;
        (self.drawn, self.drawn_at) = (self.total, clock::now_ms());
        self.draw(rate);
    }

    /// « 123,4 Mo  1,8 Mo/s » ; la vitesse n'apparaît que pendant une copie.
    fn draw(&self, rate: u64) {
        let mut line = [0u16; 32];
        let mut at = tenths_of_mb(self.total, &mut line, 0);
        at = push(&mut line, at, b" Mo");
        if rate > 0 {
            at = push(&mut line, at, b"   ");
            at = tenths_of_mb(rate, &mut line, at);
            at = push(&mut line, at, b" Mo/s");
        }
        let palette = theme::palette();
        let x = (WIDTH - COUNTER_WIDTH) / 2;
        minirust_sdk::display::fill(x, COUNTER_Y, COUNTER_WIDTH, COUNTER_HEIGHT, palette.panel);
        text::draw_centered(x, COUNTER_WIDTH, COUNTER_Y + 2, &line[..at], palette.text);
    }
}

/// Écrit `bytes` en mégaoctets avec une décimale (« 12,3 ») à partir de `at`.
fn tenths_of_mb(bytes: u64, line: &mut [u16; 32], at: usize) -> usize {
    let tenths = (bytes * 10 / (1024 * 1024)) as u32;
    let mut digits = [0u16; 10];
    let whole = text::number(tenths / 10, &mut digits);
    let mut at = at;
    for c in whole {
        line[at] = *c;
        at += 1;
    }
    line[at] = b',' as u16;
    line[at + 1] = b'0' as u16 + (tenths % 10) as u16;
    at + 2
}

fn push(line: &mut [u16; 32], at: usize, ascii: &[u8]) -> usize {
    for (i, c) in ascii.iter().enumerate() {
        line[at + i] = *c as u16;
    }
    at + ascii.len()
}
