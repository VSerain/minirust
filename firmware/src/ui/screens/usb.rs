//! Câble USB branché : choix du mode, puis écran d'attente jusqu'au débranchement.
//!
//! Le contrôleur USB n'est pas écrit. Dans l'émulateur, la page joue le rôle du PC : elle
//! remplace le contenu de la mémoire interne pendant que le câble est branché.
use crate::resources::{Image, Text};
use crate::ui::components::{background, dialog, text};
use crate::ui::context::Context;
use crate::ui::theme;
use echo_sdk::display::WIDTH;
use echo_sdk::keys::Key;
use echo_sdk::usb;

const CONNECTED: Text = Text(219);
const EJECT_FIRST: Text = Text(220);
const OPTIONS: Text = Text(221);
const FILES: Text = Text(222);
const AUDIO: Text = Text(223);
const TITLE_Y: u16 = 66;
const DETAIL_Y: u16 = 90;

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
    ctx.player.stop();
    background::draw(&mut ctx.pack, Image::ListBackground);
    let (title, detail) = (ctx.text(CONNECTED), ctx.text(EJECT_FIRST));
    let color = theme::palette().text;
    text::draw_centered(0, WIDTH, TITLE_Y, title.as_slice(), color);
    text::draw_centered(0, WIDTH, DETAIL_Y, detail.as_slice(), color);
    while usb::cable() {
        ctx.gesture();
    }
    ctx.storage_changed();
}
