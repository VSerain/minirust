//! Écrans Bluetooth : recherche d'appareils et appareils appairés.
use crate::engine::bluetooth::{Connection, Device, MAX_DEVICES};
use crate::resources::texts::Label;
use crate::resources::{Image, Text};
use crate::ui::components::list::{self, Panel, RowState};
use crate::ui::components::marquee::{self, Marquee};
use crate::ui::components::{background, dialog};
use crate::ui::context::Context;
use crate::ui::theme;
use echo_sdk::clock;
use echo_sdk::keys::Key;

const SEARCHING: Text = Text(123);
/// Titre de la liste pendant une connexion, puis message de réussite, comme l'origine.
const CONNECTING: Text = Text(124);
const CONNECTED: Text = Text(126);
const PAIRED: Text = Text(302);
const DISCONNECT_QUESTION: Text = Text(121);
const NOT_ON: Text = Text(128);
const NOT_PAIRED: Text = Text(130);
const NAME_OFFSET: u16 = 15;
const NAME_WIDTH: u16 = 103;
const MESSAGE_MS: u32 = 1000;

fn draw(ctx: &mut Context, title: Text, names: &[Label], cursor: usize) {
    let title = ctx.text(title);
    background::draw(&mut ctx.pack, Image::ListBackground);
    ctx.draw_status(title.as_slice());
    for (row, name) in names.iter().enumerate() {
        let selected = row == cursor;
        list::draw_empty(&mut ctx.pack, Panel::Left, row, if selected { RowState::Selected } else { RowState::Normal });
        list::append(Panel::Left, row, NAME_OFFSET, name.as_slice(), theme::row_text(selected), NAME_WIDTH);
    }
}

fn message(ctx: &mut Context, text: Text) {
    let label = ctx.text(text);
    dialog::draw(&mut ctx.pack, label.as_slice());
    ctx.wait_ms(MESSAGE_MS);
}

/// Attend le résultat d'une connexion. Vrai si elle a réussi. Pendant l'attente, la liste
/// `names` reste affichée sous le titre « Connexion en cours » ; une réussite est annoncée
/// une seconde sur la liste assombrie.
fn connect(ctx: &mut Context, device: Device, names: &[Label], cursor: usize) -> bool {
    draw(ctx, CONNECTING, names, cursor);
    ctx.bluetooth.connect(device);
    while ctx.bluetooth.connection() == Connection::Pending {
        ctx.gesture();
    }
    let done = ctx.bluetooth.connection() == Connection::Done;
    if done {
        ctx.message_over(CONNECTED, MESSAGE_MS, |ctx| draw(ctx, CONNECTING, names, cursor));
    }
    done
}

/// Liste les appareils trouvés. Lecture en connecte un, Retour sort. Renvoie vrai si un
/// appareil a été connecté : l'origine referme alors aussi le sous-menu Bluetooth.
pub fn search(ctx: &mut Context) -> bool {
    if !ctx.bluetooth.is_on() {
        message(ctx, NOT_ON);
        return false;
    }
    ctx.bluetooth.scan();
    let mut cursor = 0;
    let mut shown = usize::MAX;
    let mut name = Marquee::new(list::text_zone(Panel::Left, 0, NAME_OFFSET, NAME_WIDTH), Label::EMPTY);
    let mut next_step = clock::now_ms() + marquee::STEP_MS;
    loop {
        let count = ctx.bluetooth.devices().len();
        if count != shown {
            shown = count;
            let mut names = [Label::EMPTY; MAX_DEVICES];
            for (slot, device) in names.iter_mut().zip(ctx.bluetooth.devices()) {
                *slot = device.name;
            }
            draw(ctx, SEARCHING, &names[..count], cursor);
            if cursor < count {
                let row = cursor;
                name = Marquee::new(list::text_zone(Panel::Left, row, NAME_OFFSET, NAME_WIDTH), names[row]);
                name.draw(&mut ctx.pack);
            }
        }
        let now = clock::now_ms();
        if now.wrapping_sub(next_step) as i32 >= 0 {
            next_step = now + marquee::STEP_MS;
            name.step(&mut ctx.pack);
        }
        match ctx.key() {
            Some(Key::Minus) if count > 0 => cursor = (cursor + 1) % count,
            Some(Key::Plus) if count > 0 => cursor = (cursor + count - 1) % count,
            Some(Key::Play) if count > 0 => {
                let device = ctx.bluetooth.devices()[cursor];
                let mut names = [Label::EMPTY; MAX_DEVICES];
                for (slot, found) in names.iter_mut().zip(ctx.bluetooth.devices()) {
                    *slot = found.name;
                }
                if connect(ctx, device, &names[..count], cursor) {
                    paired(ctx);
                    return true;
                }
            }
            Some(Key::Back) => return false,
            _ => continue,
        }
        shown = usize::MAX;
    }
}

/// Montre l'appareil appairé. Lecture le connecte, ou propose de le déconnecter.
pub fn paired(ctx: &mut Context) {
    if !ctx.bluetooth.is_on() {
        return message(ctx, NOT_ON);
    }
    let Some(device) = ctx.bluetooth.paired().copied() else { return message(ctx, NOT_PAIRED) };
    loop {
        draw(ctx, PAIRED, &[device.name], 0);
        match ctx.wait_key() {
            Key::Back => return,
            Key::Play if ctx.bluetooth.connected().is_some() => {
                if ctx.confirm_over(DISCONNECT_QUESTION, |ctx| draw(ctx, PAIRED, &[device.name], 0)) {
                    ctx.bluetooth.disconnect();
                }
            }
            Key::Play => {
                connect(ctx, device, &[device.name], 0);
            }
            _ => {}
        }
    }
}
