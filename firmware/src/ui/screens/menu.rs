//! Écran de réglages à deux panneaux, le même partout : catégories à gauche, options à
//! droite. Il est piloté par des tables (`music_settings`, `system_settings`), il suffit
//! donc d'y ajouter une ligne pour ajouter un réglage.
use crate::engine::playback::health;
use crate::engine::storage::drives::Drive;
use crate::engine::storage::settings::{Choice, Settings, MAX_BALANCE};
use crate::resources::texts::{self, Label};
use crate::resources::{Image, Text};
use crate::ui::components::list::{self, Panel, RowState};
use crate::ui::components::{background, balance_gauge, option_list, text};
use crate::ui::context::Context;
use super::{bluetooth, clock, custom_eq, system_settings, time_setting, volume};
use crate::engine::effects::equalizer::CUSTOM;
use crate::ui::theme::{self, VISIBLE_ROWS};
use echo_sdk::keys::Key;

const ICON_OFFSET: u16 = 0;
/// Haut des icônes de gauche sous le haut de la ligne. L'origine les place un pixel plus
/// haut dans les réglages système que dans les réglages musicaux, même pour une icône
/// partagée.
const ICON_TOP: u16 = 2;
const SYSTEM_ICON_TOP: u16 = 1;
const LABEL_OFFSET: u16 = 15;
const SUBMENU_OFFSET: u16 = 16;
const SUBMENU_ICON_X: u16 = 2;
const SUBMENU_ICON_TOP: u16 = 4;
const LANGUAGE_FIRST: u16 = 350;
const LEFT_LABEL_WIDTH: u16 = 103;
const RIGHT_LABEL_WIDTH: u16 = 148;
const LEGEND_X: u16 = 138;
const SECTOR_BYTES: u64 = 512;
const GIGABYTE: u64 = 1 << 30;
const BLUETOOTH_ON: usize = 0;
const RESET_QUESTION: Text = Text(64);
const FIRMWARE_VERSION: &[u8] = b"Rust 0.1";
/// Texte de l'écran « formats » du firmware d'origine.
const FORMATS: [&[u8]; 6] = [
    b"DSD64,DSD128,DSD256",
    b"WAV:24bit/192kHz",
    b"FLAC:24bit/192kHz",
    b"APE: 24bit/192kHz",
    b"MP3/OGG/M4A/WMA",
    b"NO support SACD and DTS",
];
/// Après une remise à zéro, le lecteur redemande sa langue.
const LANGUAGE_AFTER_RESET: Item = Item { label: Text(349), icon: Image::IconLanguage, entry: Entry::Language };
const LEGEND_Y: u16 = 97;
const VOLUME_LEGEND_X: u16 = 148;
const VOLUME_LEGEND_Y: u16 = 73;

pub enum Entry {
    /// Une valeur parmi plusieurs textes.
    Choice(Choice, &'static [Text]),
    Language,
    Balance,
    VolumeLimit,
    /// Recherche d'appareils et appareils appairés.
    BluetoothSearch,
    BluetoothPaired,
    /// Grande horloge.
    Clock,
    /// Réglage de la date et de l'heure.
    SetTime,
    Submenu(&'static [Item]),
    /// Informations sur le produit.
    Info,
    /// Formats de fichiers acceptés.
    Formats,
    /// Retour aux réglages d'usine, après confirmation.
    Reset,
}

pub struct Item {
    pub label: Text,
    pub icon: Image,
    pub entry: Entry,
}

fn language_label(index: usize) -> Label {
    texts::load(Text(LANGUAGE_FIRST + index as u16), index as u8)
}

/// Écrit une taille en gigaoctets, avec deux décimales.
fn push_gigabytes(label: &mut Label, sectors: u32) {
    let hundredths = sectors as u64 * SECTOR_BYTES * 100 / GIGABYTE;
    let mut digits = [0u16; 10];
    for c in text::number((hundredths / 100) as u32, &mut digits) {
        label.push(*c);
    }
    label.push(b'.' as u16);
    label.push(b'0' as u16 + (hundredths / 10 % 10) as u16);
    label.push(b'0' as u16 + (hundredths % 10) as u16);
    label.push(b'G' as u16);
    label.push(b'B' as u16);
}

fn draw_info(ctx: &mut Context) {
    let color = theme::row_text(false);
    list::draw_row(&mut ctx.pack, Panel::Right, 0, Label::ascii(b"Echo Mini Rust").as_slice(), color, RowState::Normal);
    list::draw_row(&mut ctx.pack, Panel::Right, 1, Label::ascii(FIRMWARE_VERSION).as_slice(), color, RowState::Normal);
    let mut label = Label::EMPTY;
    if let Some(volume) = ctx.drives.volume(Drive::Internal) {
        if let Some(free) = volume.free_sectors() {
            push_gigabytes(&mut label, free);
            label.push(b'/' as u16);
        }
        push_gigabytes(&mut label, volume.total_sectors());
    }
    list::draw_row(&mut ctx.pack, Panel::Right, 2, label.as_slice(), color, RowState::Normal);
    // Santé de la lecture depuis l'allumage : coupures, et réserve d'avance la plus basse.
    let mut digits = [0u16; 10];
    let mut label = Label::ascii(b"Coupures: ");
    for c in text::number(health::underruns(), &mut digits) {
        label.push(*c);
    }
    list::draw_row(&mut ctx.pack, Panel::Right, 3, label.as_slice(), color, RowState::Normal);
    let mut label = Label::ascii(b"Reserve: ");
    match health::min_reserve_ms() {
        Some(ms) => {
            for c in text::number(ms, &mut digits) {
                label.push(*c);
            }
            for c in b" ms" {
                label.push(*c as u16);
            }
        }
        None => label.push(b'-' as u16),
    }
    list::draw_row(&mut ctx.pack, Panel::Right, 4, label.as_slice(), color, RowState::Normal);
    // Lectures refaites après une erreur signalée par le contrôleur (carte ou mémoire).
    let mut label = Label::ascii(b"Erreurs lecture: ");
    for c in text::number(echo_sdk::mmc::data_errors(), &mut digits) {
        label.push(*c);
    }
    list::draw_row(&mut ctx.pack, Panel::Right, 5, label.as_slice(), color, RowState::Normal);
}

/// Aperçu de l'option dans le panneau droit, ou sa liste quand on y est entré.
fn draw_right(ctx: &mut Context, item: &Item, cursor: Option<usize>) {
    match &item.entry {
        Entry::Choice(choice, options) => {
            let language = ctx.settings.language;
            let selected = ctx.settings.get(*choice);
            option_list::draw(&mut ctx.pack, options.len(), selected, cursor, |i| texts::load(options[i], language));
            if *choice == Choice::KeyMode {
                ctx.pack.draw(Image::KeyModeLegend, LEGEND_X, LEGEND_Y);
            }
            if *choice == Choice::VolumeKeys {
                ctx.pack.draw(Image::VolumeKeysLegend, VOLUME_LEGEND_X, VOLUME_LEGEND_Y);
            }
        }
        Entry::Language => {
            let selected = ctx.settings.language as usize;
            option_list::draw(&mut ctx.pack, texts::LANGUAGES as usize, selected, cursor, language_label);
        }
        Entry::Submenu(items) => {
            for (row, sub) in items.iter().take(VISIBLE_ROWS).enumerate() {
                let selected = cursor == Some(row);
                let state = if selected { RowState::Selected } else { RowState::Normal };
                list::draw_empty(&mut ctx.pack, Panel::Right, row, state);
                let shift = selected as u16;
                list::draw_image_at(&mut ctx.pack, Panel::Right, row, SUBMENU_ICON_X + shift, SUBMENU_ICON_TOP + shift, Image::SubmenuIcon);
                list::append(Panel::Right, row, SUBMENU_OFFSET, ctx.text(sub.label).as_slice(), theme::row_text(selected), RIGHT_LABEL_WIDTH);
            }
        }
        Entry::Balance => {
            let title = ctx.text(item.label);
            balance_gauge::draw(&mut ctx.pack, title.as_slice(), ctx.settings.balance, cursor.is_some());
        }
        Entry::VolumeLimit | Entry::Clock | Entry::SetTime | Entry::BluetoothSearch | Entry::BluetoothPaired => {}
        Entry::Info => draw_info(ctx),
        Entry::Formats => {
            for (row, line) in FORMATS.iter().enumerate() {
                list::draw_row(&mut ctx.pack, Panel::Right, row, Label::ascii(line).as_slice(), theme::row_text(false), RowState::Normal);
            }
        }
        Entry::Reset => {}
    }
}

/// Dessine le menu : `items` à gauche, `right` à droite. Un sous-menu s'ouvre à droite, et la
/// liste principale reste affichée.
fn draw(ctx: &mut Context, title: Text, items: &[Item], cursor: usize, right: &Item, inside: Option<usize>) {
    let title = ctx.text(title);
    background::draw(&mut ctx.pack, Image::ListBackground);
    ctx.draw_status(title.as_slice());
    let first = list::page_start(cursor);
    for index in first..items.len().min(first + VISIBLE_ROWS) {
        draw_left_row(ctx, items, index, index == cursor);
    }
    draw_right(ctx, right, inside);
}

/// La ligne `index` du menu de gauche, dans sa page.
fn draw_left_row(ctx: &mut Context, items: &[Item], index: usize, selected: bool) {
    let row = index - list::page_start(index);
    list::draw_empty(&mut ctx.pack, Panel::Left, row, if selected { RowState::Selected } else { RowState::Normal });
    let icon = if selected { items[index].icon } else { items[index].icon.unselected() };
    let top = if core::ptr::eq(items, system_settings::ITEMS) { SYSTEM_ICON_TOP } else { ICON_TOP };
    list::draw_image_at(&mut ctx.pack, Panel::Left, row, ICON_OFFSET, top, icon);
    list::append(Panel::Left, row, LABEL_OFFSET, ctx.text(items[index].label).as_slice(), theme::row_text(selected), LEFT_LABEL_WIDTH);
}

/// Montre tout de suite l'option visée, sans l'enregistrer. Seuls l'égaliseur et la
/// luminosité le font sur le firmware d'origine : le reste attend la validation.
fn preview(ctx: &mut Context, entry: &Entry, value: usize) {
    match entry {
        Entry::Choice(Choice::Equalizer, _) => ctx.player.preview_equalizer(value, &ctx.settings.custom_eq, &ctx.settings),
        Entry::Choice(Choice::Brightness, _) => ctx.preview_brightness(value),
        _ => {}
    }
}

/// Enregistre l'option validée, et l'applique au son en cours. Renvoie vrai si un appareil
/// Bluetooth vient d'être connecté.
fn validate(ctx: &mut Context, entry: &Entry) -> bool {
    ctx.settings.save();
    if let Entry::Choice(choice, _) = entry {
        ctx.player.apply_choice(*choice, &ctx.settings);
        match choice {
            Choice::Theme => ctx.apply_theme(),
            Choice::AutoOff => ctx.arm_auto_off(),
            Choice::Bluetooth => {
                let on = ctx.settings.get(Choice::Bluetooth) == BLUETOOTH_ON;
                ctx.bluetooth.power(on);
                if on {
                    return bluetooth::search(ctx);
                }
            }
            _ => {}
        }
    }
    false
}

/// Choix d'une option dans le panneau droit. Retour abandonne l'aperçu en cours. Renvoie
/// vrai s'il faut aussi refermer le sous-menu, après une connexion Bluetooth.
fn choose(ctx: &mut Context, items: &[Item], row: usize, item: &Item, count: usize, current: fn(&Settings, &Entry) -> usize, set: fn(&mut Settings, &Entry, usize)) -> bool {
    let entry = &item.entry;
    let mut cursor = current(&ctx.settings, entry);
    // Seul le panneau droit change d'un pas à l'autre ; tout est redessiné au départ et
    // après Lecture, qui peut ouvrir un autre écran ou changer de thème.
    let mut fresh = true;
    loop {
        if core::mem::take(&mut fresh) {
            draw(ctx, item.label, items, row, item, Some(cursor));
        } else {
            draw_right(ctx, item, Some(cursor));
        }
        match ctx.wait_key() {
            Key::Minus => {
                cursor = (cursor + 1) % count;
                preview(ctx, entry, cursor);
            }
            Key::Plus => {
                cursor = (cursor + count - 1) % count;
                preview(ctx, entry, cursor);
            }
            Key::Play => {
                // « Personnalisé » ouvre son écran. En sortir par Lecture ou par Retour
                // choisit cette option, comme sur le firmware d'origine.
                if matches!(entry, Entry::Choice(Choice::Equalizer, _)) && cursor == CUSTOM {
                    custom_eq::run(ctx);
                }
                fresh = true;
                set(&mut ctx.settings, entry, cursor);
                let connected = validate(ctx, entry);
                // Allumer le Bluetooth ouvre la recherche ; en la quittant, l'origine revient
                // au sous-menu, pas à ce choix. Après une connexion, elle revient au menu.
                if matches!(entry, Entry::Choice(Choice::Bluetooth, _)) && ctx.settings.get(Choice::Bluetooth) == BLUETOOTH_ON {
                    return connected;
                }
            }
            Key::Back => {
                if cursor != current(&ctx.settings, entry) {
                    let saved = current(&ctx.settings, entry);
                    preview(ctx, entry, saved);
                }
                return false;
            }
            _ => {}
        }
    }
}

fn change_balance(ctx: &mut Context, items: &[Item], row: usize, item: &Item) {
    draw(ctx, item.label, items, row, item, Some(0));
    loop {
        let key = ctx.wait_key();
        let balance = &mut ctx.settings.balance;
        match key {
            Key::Minus => *balance = (*balance + 1).min(MAX_BALANCE),
            Key::Plus => *balance = (*balance - 1).max(-MAX_BALANCE),
            // La valeur s'entend déjà : les deux touches la gardent.
            Key::Back | Key::Play => {
                ctx.settings.save();
                return;
            }
            _ => continue,
        }
        ctx.player.apply_volume(&ctx.settings);
        draw_right(ctx, item, Some(0));
    }
}

fn get_value(settings: &Settings, entry: &Entry) -> usize {
    match entry {
        Entry::Choice(choice, _) => settings.get(*choice),
        _ => settings.language as usize,
    }
}

fn set_value(settings: &mut Settings, entry: &Entry, value: usize) {
    match entry {
        Entry::Choice(choice, _) => settings.set(*choice, value),
        _ => settings.language = value as u8,
    }
}

/// Parcourt un sous-menu dans le panneau droit.
fn browse_submenu(ctx: &mut Context, items: &[Item], row: usize, item: &Item, entries: &'static [Item]) {
    let mut cursor = 0;
    let mut fresh = true;
    loop {
        if core::mem::take(&mut fresh) {
            draw(ctx, item.label, items, row, item, Some(cursor));
        } else {
            draw_right(ctx, item, Some(cursor));
        }
        match ctx.wait_key() {
            Key::Minus => cursor = (cursor + 1) % entries.len(),
            Key::Plus => cursor = (cursor + entries.len() - 1) % entries.len(),
            Key::Play => {
                if open(ctx, item.label, items, row, &entries[cursor]) {
                    return;
                }
                fresh = true;
            }
            Key::Back => return,
            _ => {}
        }
    }
}

/// Ouvre `item`, qui est la ligne `row` de `items` ou une entrée de son sous-menu. `title`
/// est celui du menu, que reprend le fond assombri des questions. Renvoie vrai s'il faut
/// refermer le sous-menu qui contient `item`.
fn open(ctx: &mut Context, title: Text, items: &[Item], row: usize, item: &Item) -> bool {
    let behind = |ctx: &mut Context| draw(ctx, title, items, row, item, None);
    match &item.entry {
        Entry::Choice(_, options) => return choose(ctx, items, row, item, options.len(), get_value, set_value),
        Entry::BluetoothSearch => return bluetooth::search(ctx),
        Entry::Language => {
            choose(ctx, items, row, item, texts::LANGUAGES as usize, get_value, set_value);
        }
        Entry::Balance => change_balance(ctx, items, row, item),
        Entry::VolumeLimit => volume::run_limit(ctx, item.label),
        Entry::BluetoothPaired => bluetooth::paired(ctx),
        Entry::Clock => clock::run(ctx),
        Entry::SetTime => time_setting::run(ctx),
        Entry::Submenu(entries) => browse_submenu(ctx, items, row, item, entries),
        Entry::Info | Entry::Formats => {}
        Entry::Reset => {
            if ctx.confirm_over(RESET_QUESTION, behind) {
                ctx.restore_defaults();
                open(ctx, title, items, row, &LANGUAGE_AFTER_RESET);
            }
        }
    }
    false
}

/// Parcourt un menu, et sauvegarde les réglages en le quittant.
pub fn run(ctx: &mut Context, title: Text, items: &'static [Item]) {
    let mut cursor = 0;
    // Ligne choisie à l'écran ; `None` : tout est à redessiner. Dans la même page, deux
    // lignes à gauche, et le panneau droit, qui montre l'entrée choisie.
    let mut shown: Option<usize> = None;
    loop {
        match shown {
            Some(previous) if list::same_page(previous, cursor) => {
                if previous != cursor {
                    draw_left_row(ctx, items, previous, false);
                    draw_left_row(ctx, items, cursor, true);
                    list::clear_panel(&mut ctx.pack, Panel::Right);
                    draw_right(ctx, &items[cursor], None);
                }
            }
            _ => draw(ctx, title, items, cursor, &items[cursor], None),
        }
        shown = Some(cursor);
        match ctx.wait_key() {
            Key::Minus => cursor = (cursor + 1) % items.len(),
            Key::Plus => cursor = (cursor + items.len() - 1) % items.len(),
            Key::Play => {
                // Après Retour maintenu, `wait_key` rend Retour jusqu'à l'accueil.
                open(ctx, title, items, cursor, &items[cursor]);
                shown = None;
            }
            Key::Back => {
                ctx.settings.save();
                return;
            }
            _ => {}
        }
    }
}
