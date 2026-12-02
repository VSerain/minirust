//! Écran de réglages à deux panneaux, le même partout : catégories à gauche, options à
//! droite. Il est piloté par des tables (`music_settings`, `system_settings`), il suffit
//! donc d'y ajouter une ligne pour ajouter un réglage.
//!
//! Porté sur le moteur de rendu : un seul écran à états (menu, choix d'une option,
//! sous-menu, balance) au lieu de boucles imbriquées ; le panneau droit est un composant
//! dont le contenu est préparé à chaque changement.
use crate::engine::playback::health;
use crate::engine::storage::drives::Drive;
use crate::engine::storage::settings::{Choice, Settings, MAX_BALANCE};
use crate::resources::texts::{self, Label};
use crate::resources::{Image, Text};
use crate::resources::Pack;
use crate::ui::components::list::{self, ListFrame, ListLayer, ListView, PageLabels, Panel, RowState, Rows};
use crate::ui::components::{balance_gauge, text};
use crate::ui::context::Context;
use crate::ui::navigator::{self, Event, Input, Nav, Screen};
use crate::ui::render::{render_all, Component, Dirty, Layers};
use minirust_sdk::display::Rect;
use super::{bluetooth, clock, custom_eq, system_settings, time_setting, volume};
use crate::engine::effects::equalizer::CUSTOM;
use crate::ui::theme::{self, VISIBLE_ROWS};
use minirust_sdk::keys::Key;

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
/// Boutons radio des options, comme `option_list`.
const RADIO_X: u16 = 5;
const RADIO_TOP: u16 = 5;
const RADIO_LABEL_OFFSET: u16 = 16;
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
    /// Mode debug (version `etapes`) : Lecture l'allume ou l'éteint.
    #[cfg(feature = "etapes")]
    Debug,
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

/// Lignes de l'écran « informations » : produit, version, place, santé de la lecture.
fn info_lines(ctx: &mut Context) -> [Label; VISIBLE_ROWS] {
    let mut lines = [Label::EMPTY; VISIBLE_ROWS];
    lines[0] = Label::ascii(b"Echo Mini Rust");
    lines[1] = Label::ascii(FIRMWARE_VERSION);
    if let Some(volume) = ctx.drives.volume(Drive::Internal) {
        if let Some(free) = volume.free_sectors() {
            push_gigabytes(&mut lines[2], free);
            lines[2].push(b'/' as u16);
        }
        push_gigabytes(&mut lines[2], volume.total_sectors());
    }
    // Santé de la lecture depuis l'allumage : coupures, et réserve d'avance la plus basse.
    let mut digits = [0u16; 10];
    lines[3] = Label::ascii(b"Coupures: ");
    for c in text::number(health::underruns(), &mut digits) {
        lines[3].push(*c);
    }
    lines[4] = Label::ascii(b"Reserve: ");
    match health::min_reserve_ms() {
        Some(ms) => {
            for c in text::number(ms, &mut digits) {
                lines[4].push(*c);
            }
            for c in b" ms" {
                lines[4].push(*c as u16);
            }
        }
        None => lines[4].push(b'-' as u16),
    }
    // Lectures refaites après une erreur signalée par le contrôleur (carte ou mémoire).
    lines[5] = Label::ascii(b"Erreurs lecture: ");
    for c in text::number(minirust_sdk::mmc::data_errors(), &mut digits) {
        lines[5].push(*c);
    }
    lines
}

/// Ce que montre le panneau droit, préparé d'avance.
enum Right {
    Empty,
    /// Options à boutons radio : la valeur enregistrée, la ligne visée (une fois entré).
    Options { count: usize, selected: usize, cursor: Option<usize>, page: PageLabels, legend: Option<(Image, u16, u16)> },
    /// Les six premières entrées d'un sous-menu.
    Submenu { count: usize, cursor: Option<usize>, labels: [Label; VISIBLE_ROWS] },
    /// Lignes de texte fixes (informations, formats).
    Lines { count: usize, labels: [Label; VISIBLE_ROWS] },
    Balance { title: Label, value: i8, editing: bool },
}

impl Right {
    /// Aperçu de `item`, ou sa liste quand on y est entré (`cursor`).
    fn of(ctx: &mut Context, item: &Item, cursor: Option<usize>) -> Right {
        match &item.entry {
            Entry::Choice(choice, options) => {
                let language = ctx.settings.language;
                let selected = ctx.settings.get(*choice);
                let mut page = PageLabels::new();
                page.load(cursor.unwrap_or(selected), options.len(), |i| texts::load(options[i], language));
                let legend = match choice {
                    Choice::KeyMode => Some((Image::KeyModeLegend, LEGEND_X, LEGEND_Y)),
                    Choice::VolumeKeys => Some((Image::VolumeKeysLegend, VOLUME_LEGEND_X, VOLUME_LEGEND_Y)),
                    _ => None,
                };
                Right::Options { count: options.len(), selected, cursor, page, legend }
            }
            Entry::Language => {
                let selected = ctx.settings.language as usize;
                let mut page = PageLabels::new();
                page.load(cursor.unwrap_or(selected), texts::LANGUAGES as usize, language_label);
                Right::Options { count: texts::LANGUAGES as usize, selected, cursor, page, legend: None }
            }
            Entry::Submenu(items) => {
                let mut labels = [Label::EMPTY; VISIBLE_ROWS];
                for (label, sub) in labels.iter_mut().zip(items.iter()) {
                    *label = ctx.text(sub.label);
                }
                Right::Submenu { count: items.len().min(VISIBLE_ROWS), cursor, labels }
            }
            Entry::Balance => Right::Balance { title: ctx.text(item.label), value: ctx.settings.balance, editing: cursor.is_some() },
            Entry::Info => Right::Lines { count: VISIBLE_ROWS, labels: info_lines(ctx) },
            Entry::Formats => Right::Lines { count: FORMATS.len(), labels: core::array::from_fn(|i| FORMATS.get(i).map_or(Label::EMPTY, |line| Label::ascii(line))) },
            Entry::VolumeLimit | Entry::Clock | Entry::SetTime | Entry::BluetoothSearch | Entry::BluetoothPaired | Entry::Reset => Right::Empty,
            #[cfg(feature = "etapes")]
            Entry::Debug => {
                let mut labels = [Label::EMPTY; VISIBLE_ROWS];
                labels[0] = Label::ascii(if crate::ui::debug_overlay::is_on() { b"Actif" } else { b"Coupe" });
                labels[1] = Label::ascii(b"Lecture: changer");
                Right::Lines { count: 2, labels }
            }
        }
    }
}

impl Component for Right {
    fn area(&self) -> Rect {
        ListView::new(Panel::Right, 0).area()
    }

    fn draw(&self, pack: &mut Pack) {
        match self {
            Right::Empty => {}
            Right::Options { count, selected, cursor, page, legend } => {
                for row in 0..VISIBLE_ROWS {
                    let index = page.first + row;
                    if index >= *count {
                        break;
                    }
                    let focused = *cursor == Some(index);
                    list::draw_empty(pack, Panel::Right, row, if focused { RowState::Selected } else { RowState::Normal });
                    let radio = Image::Radio { checked: index == *selected, focused };
                    list::draw_image_at(pack, Panel::Right, row, RADIO_X, RADIO_TOP, radio);
                    list::append(Panel::Right, row, RADIO_LABEL_OFFSET, page.get(index).as_slice(), theme::row_text(focused), RIGHT_LABEL_WIDTH);
                }
                if let Some((image, x, y)) = legend {
                    pack.draw(*image, *x, *y);
                }
            }
            Right::Submenu { count, cursor, labels } => {
                for (row, label) in labels.iter().take(*count).enumerate() {
                    let selected = *cursor == Some(row);
                    list::draw_empty(pack, Panel::Right, row, if selected { RowState::Selected } else { RowState::Normal });
                    let shift = selected as u16;
                    list::draw_image_at(pack, Panel::Right, row, SUBMENU_ICON_X + shift, SUBMENU_ICON_TOP + shift, Image::SubmenuIcon);
                    list::append(Panel::Right, row, SUBMENU_OFFSET, label.as_slice(), theme::row_text(selected), RIGHT_LABEL_WIDTH);
                }
            }
            Right::Lines { count, labels } => {
                for (row, label) in labels.iter().take(*count).enumerate() {
                    list::draw_row(pack, Panel::Right, row, label.as_slice(), theme::row_text(false), RowState::Normal);
                }
            }
            Right::Balance { title, value, editing } => balance_gauge::draw(pack, title.as_slice(), *value, *editing),
        }
    }
}

/// Les entrées du menu, dans le panneau gauche.
struct ItemRows<'a> {
    items: &'static [Item],
    page: &'a PageLabels,
}

impl Rows for ItemRows<'_> {
    fn count(&self) -> usize {
        self.items.len()
    }

    fn draw(&self, pack: &mut Pack, panel: Panel, row: usize, index: usize, selected: bool) {
        let item = &self.items[index];
        let icon = if selected { item.icon } else { item.icon.unselected() };
        let top = if core::ptr::eq(self.items, system_settings::ITEMS) { SYSTEM_ICON_TOP } else { ICON_TOP };
        list::draw_image_at(pack, panel, row, ICON_OFFSET, top, icon);
        list::append(panel, row, LABEL_OFFSET, self.page.get(index).as_slice(), theme::row_text(selected), LEFT_LABEL_WIDTH);
    }
}

/// Où l'on est dans le menu.
#[derive(Clone, Copy)]
enum Mode {
    /// Le menu principal : le panneau droit montre l'entrée choisie.
    Main,
    /// Choix d'une option dans le panneau droit, depuis le menu ou depuis un sous-menu.
    Choose { item: &'static Item, cursor: usize, parent: Option<(&'static Item, usize)> },
    /// Un sous-menu ouvert dans le panneau droit.
    Submenu { item: &'static Item, cursor: usize },
    Balance { item: &'static Item, parent: Option<(&'static Item, usize)> },
}

struct MenuScreen {
    title: Text,
    items: &'static [Item],
    frame: ListFrame,
    list: ListView,
    page: PageLabels,
    mode: Mode,
    right: Right,
}

impl MenuScreen {
    /// Titre, panneau droit et page de gauche selon l'état ; tout est à redessiner.
    fn show(&mut self, ctx: &mut Context, dirty: &mut Dirty) {
        let (title, item, cursor) = match self.mode {
            Mode::Main => (self.title, &self.items[self.list.cursor], None),
            Mode::Choose { item, cursor, .. } => (item.label, item, Some(cursor)),
            Mode::Submenu { item, cursor } => (item.label, item, Some(cursor)),
            Mode::Balance { item, .. } => (item.label, item, Some(0)),
        };
        self.frame = ListFrame::new(ctx.text(title));
        let items = self.items;
        self.page.load(self.list.cursor, items.len(), |i| ctx.text(items[i].label));
        self.right = Right::of(ctx, item, cursor);
        dirty.add(Rect::SCREEN);
    }

    /// Seul le panneau droit change.
    fn show_right(&mut self, ctx: &mut Context, item: &Item, cursor: Option<usize>, dirty: &mut Dirty) {
        self.right = Right::of(ctx, item, cursor);
        dirty.add(self.right.area());
    }

    /// Ouvre `item`, une entrée du menu ou de son sous-menu `parent`. Les écrans à part
    /// (horloge, volume, Bluetooth…) s'ouvrent et se referment ici ; un choix, un sous-menu
    /// ou la balance deviennent l'état du menu.
    fn open(&mut self, ctx: &mut Context, item: &'static Item, parent: Option<(&'static Item, usize)>) {
        match &item.entry {
            Entry::Choice(..) | Entry::Language => {
                self.mode = Mode::Choose { item, cursor: get_value(&ctx.settings, &item.entry), parent };
                return;
            }
            Entry::Submenu(_) => {
                self.mode = Mode::Submenu { item, cursor: 0 };
                return;
            }
            Entry::Balance => {
                self.mode = Mode::Balance { item, parent };
                return;
            }
            // Après une connexion, l'origine referme le sous-menu.
            Entry::BluetoothSearch => {
                if bluetooth::search(ctx) {
                    self.mode = Mode::Main;
                }
            }
            Entry::VolumeLimit => volume::run_limit(ctx, item.label),
            Entry::BluetoothPaired => bluetooth::paired(ctx),
            Entry::Clock => clock::run(ctx),
            Entry::SetTime => time_setting::run(ctx),
            Entry::Info | Entry::Formats => {}
            #[cfg(feature = "etapes")]
            Entry::Debug => crate::ui::debug_overlay::toggle(),
            Entry::Reset => {
                if ctx.confirm_over(RESET_QUESTION, |ctx| render_all(&*self, &mut ctx.pack)) {
                    ctx.restore_defaults();
                    self.mode = Mode::Choose { item: &LANGUAGE_AFTER_RESET, cursor: get_value(&ctx.settings, &LANGUAGE_AFTER_RESET.entry), parent };
                }
            }
        }
    }

    /// Revient de `parent` : le sous-menu d'où l'on venait, ou le menu.
    fn back_to(&mut self, parent: Option<(&'static Item, usize)>) {
        self.mode = match parent {
            Some((item, cursor)) => Mode::Submenu { item, cursor },
            None => Mode::Main,
        };
    }

    fn main_event(&mut self, ctx: &mut Context, key: Key, dirty: &mut Dirty) -> Nav {
        let count = self.items.len();
        let next = match key {
            Key::Minus => (self.list.cursor + 1) % count,
            Key::Plus => (self.list.cursor + count - 1) % count,
            Key::Play => {
                // Après Retour maintenu, les touches rendent Retour jusqu'à l'accueil.
                self.open(ctx, &self.items[self.list.cursor], None);
                self.show(ctx, dirty);
                return Nav::Stay;
            }
            Key::Back => {
                ctx.settings.save();
                return Nav::Close;
            }
            _ => return Nav::Stay,
        };
        // Dans la même page : deux lignes à gauche, et le panneau droit, qui montre l'entrée.
        if list::same_page(self.list.cursor, next) {
            self.list.move_to(next, dirty);
            let item = &self.items[next];
            self.show_right(ctx, item, None, dirty);
        } else {
            self.list.cursor = next;
            self.show(ctx, dirty);
        }
        Nav::Stay
    }

    /// Choix d'une option dans le panneau droit. Retour abandonne l'aperçu en cours.
    fn choose_event(&mut self, ctx: &mut Context, key: Key, dirty: &mut Dirty) {
        let Mode::Choose { item, cursor, parent } = self.mode else { return };
        let entry = &item.entry;
        let count = match entry {
            Entry::Choice(_, options) => options.len(),
            _ => texts::LANGUAGES as usize,
        };
        let next = match key {
            Key::Minus => (cursor + 1) % count,
            Key::Plus => (cursor + count - 1) % count,
            Key::Play => {
                // « Personnalisé » ouvre son écran. En sortir par Lecture ou par Retour
                // choisit cette option, comme sur le firmware d'origine.
                if matches!(entry, Entry::Choice(Choice::Equalizer, _)) && cursor == CUSTOM {
                    custom_eq::run(ctx);
                }
                set_value(&mut ctx.settings, entry, cursor);
                let connected = validate(ctx, entry);
                // Allumer le Bluetooth ouvre la recherche ; en la quittant, l'origine revient
                // au sous-menu, pas à ce choix. Après une connexion, elle revient au menu.
                if matches!(entry, Entry::Choice(Choice::Bluetooth, _)) && ctx.settings.get(Choice::Bluetooth) == BLUETOOTH_ON {
                    if connected { self.mode = Mode::Main } else { self.back_to(parent) }
                }
                return self.show(ctx, dirty);
            }
            Key::Back => {
                let saved = get_value(&ctx.settings, entry);
                if cursor != saved {
                    preview(ctx, entry, saved);
                }
                self.back_to(parent);
                return self.show(ctx, dirty);
            }
            _ => return,
        };
        preview(ctx, entry, next);
        self.mode = Mode::Choose { item, cursor: next, parent };
        self.show_right(ctx, item, Some(next), dirty);
    }

    fn submenu_event(&mut self, ctx: &mut Context, key: Key, dirty: &mut Dirty) {
        let Mode::Submenu { item, cursor } = self.mode else { return };
        let Entry::Submenu(entries) = &item.entry else { return };
        let next = match key {
            Key::Minus => (cursor + 1) % entries.len(),
            Key::Plus => (cursor + entries.len() - 1) % entries.len(),
            Key::Play => {
                self.open(ctx, &entries[cursor], Some((item, cursor)));
                return self.show(ctx, dirty);
            }
            Key::Back => {
                self.mode = Mode::Main;
                return self.show(ctx, dirty);
            }
            _ => return,
        };
        self.mode = Mode::Submenu { item, cursor: next };
        self.show_right(ctx, item, Some(next), dirty);
    }

    fn balance_event(&mut self, ctx: &mut Context, key: Key, dirty: &mut Dirty) {
        let Mode::Balance { item, parent } = self.mode else { return };
        let balance = &mut ctx.settings.balance;
        match key {
            Key::Minus => *balance = (*balance + 1).min(MAX_BALANCE),
            Key::Plus => *balance = (*balance - 1).max(-MAX_BALANCE),
            // La valeur s'entend déjà : les deux touches la gardent.
            Key::Back | Key::Play => {
                ctx.settings.save();
                self.back_to(parent);
                return self.show(ctx, dirty);
            }
            _ => return,
        }
        ctx.player.apply_volume(&ctx.settings);
        self.show_right(ctx, item, Some(0), dirty);
    }
}

impl Layers for MenuScreen {
    fn layers(&self, visit: &mut dyn FnMut(&dyn Component)) {
        self.frame.layers(visit);
        visit(&ListLayer { view: &self.list, rows: &ItemRows { items: self.items, page: &self.page } });
        visit(&self.right);
    }
}

impl Screen for MenuScreen {
    fn input(&self) -> Input {
        Input::Keys
    }

    fn event(&mut self, ctx: &mut Context, event: Event, dirty: &mut Dirty) -> Nav {
        let Event::Key(key) = event else { return Nav::Stay };
        match self.mode {
            Mode::Main => return self.main_event(ctx, key, dirty),
            Mode::Choose { .. } => self.choose_event(ctx, key, dirty),
            Mode::Submenu { .. } => self.submenu_event(ctx, key, dirty),
            Mode::Balance { .. } => self.balance_event(ctx, key, dirty),
        }
        Nav::Stay
    }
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

/// Parcourt un menu, et sauvegarde les réglages en le quittant.
pub fn run(ctx: &mut Context, title: Text, items: &'static [Item]) {
    let mut screen = MenuScreen {
        title,
        items,
        frame: ListFrame::new(Label::EMPTY),
        list: ListView::new(Panel::Left, 0),
        page: PageLabels::new(),
        mode: Mode::Main,
        right: Right::Empty,
    };
    screen.show(ctx, &mut Dirty::new());
    navigator::run(ctx, &mut screen);
}
