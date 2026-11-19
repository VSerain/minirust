//! Écrans Bluetooth : recherche d'appareils et appareils appairés. Portés sur le moteur de
//! rendu.
use crate::engine::bluetooth::{Connection, Device, MAX_DEVICES};
use crate::resources::texts::Label;
use crate::resources::{Image, Text};
use crate::resources::Pack;
use crate::ui::components::background::Backdrop;
use crate::ui::components::dialog;
use crate::ui::components::list::{self, ListLayer, ListView, Panel, Rows};
use crate::ui::components::marquee::{self, Marquee};
use crate::ui::components::status_bar::StatusBar;
use crate::ui::context::Context;
use crate::ui::navigator::{self, Event, Input, Nav, Screen};
use crate::ui::render::{render_all, Component, Dirty, Layers};
use crate::ui::theme;
use echo_sdk::clock;
use echo_sdk::display::Rect;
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

fn message(ctx: &mut Context, text: Text) {
    let label = ctx.text(text);
    dialog::draw(&mut ctx.pack, label.as_slice());
    ctx.wait_ms(MESSAGE_MS);
}

/// Les noms des appareils, dans le panneau gauche.
struct Names<'a>(&'a [Label]);

impl Rows for Names<'_> {
    fn count(&self) -> usize {
        self.0.len()
    }

    fn draw(&self, _pack: &mut Pack, panel: Panel, row: usize, index: usize, selected: bool) {
        list::append(panel, row, NAME_OFFSET, self.0[index].as_slice(), theme::row_text(selected), NAME_WIDTH);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Recherche : la liste suit les appareils trouvés, le nom choisi défile.
    Search,
    /// L'appareil appairé, seul.
    Paired,
}

struct BluetoothScreen {
    mode: Mode,
    backdrop: Backdrop,
    status: StatusBar,
    list: ListView,
    names: [Label; MAX_DEVICES],
    count: usize,
    /// Nom choisi, qui défile (recherche seulement).
    name: Option<Marquee>,
    next_step: u32,
    paired: Option<Device>,
    /// Un appareil a été connecté pendant la recherche.
    connected: bool,
}

impl BluetoothScreen {
    fn new(ctx: &mut Context, mode: Mode, title: Text) -> BluetoothScreen {
        BluetoothScreen {
            mode,
            backdrop: Backdrop(Image::ListBackground),
            status: StatusBar { volume: ctx.settings.volume, title: ctx.text(title), playing: ctx.player.is_active() },
            list: ListView::new(Panel::Left, 0),
            names: [Label::EMPTY; MAX_DEVICES],
            count: 0,
            name: None,
            next_step: clock::now_ms() + marquee::STEP_MS,
            paired: None,
            connected: false,
        }
    }

    /// Tout est à redessiner : comme l'origine, la barre d'état et la liste sont reprises.
    fn redraw(&mut self, ctx: &mut Context, title: Text, dirty: &mut Dirty) {
        self.status = StatusBar { volume: ctx.settings.volume, title: ctx.text(title), playing: ctx.player.is_active() };
        self.name = (self.mode == Mode::Search && self.list.cursor < self.count)
            .then(|| Marquee::new(list::text_zone(Panel::Left, self.list.cursor, NAME_OFFSET, NAME_WIDTH), self.names[self.list.cursor]));
        dirty.add(Rect::SCREEN);
    }

    /// Reprend les appareils trouvés.
    fn read_devices(&mut self, ctx: &Context) {
        self.count = ctx.bluetooth.devices().len();
        for (slot, device) in self.names.iter_mut().zip(ctx.bluetooth.devices()) {
            *slot = device.name;
        }
    }

    /// Attend le résultat d'une connexion. Vrai si elle a réussi. Pendant l'attente, la liste
    /// reste affichée sous le titre « Connexion en cours » ; une réussite est annoncée une
    /// seconde sur la liste assombrie.
    fn connect(&mut self, ctx: &mut Context, device: Device) -> bool {
        let mut dirty = Dirty::new();
        self.redraw(ctx, CONNECTING, &mut dirty);
        render_all(self, &mut ctx.pack);
        ctx.bluetooth.connect(device);
        while ctx.bluetooth.connection() == Connection::Pending {
            ctx.gesture();
        }
        let done = ctx.bluetooth.connection() == Connection::Done;
        if done {
            ctx.message_over(CONNECTED, MESSAGE_MS, |ctx| render_all(self, &mut ctx.pack));
        }
        done
    }
}

impl Layers for BluetoothScreen {
    fn layers(&self, visit: &mut dyn FnMut(&dyn Component)) {
        visit(&self.backdrop);
        visit(&self.status);
        visit(&ListLayer { view: &self.list, rows: &Names(&self.names[..self.count]) });
        if let Some(name) = &self.name {
            visit(name);
        }
    }
}

impl Screen for BluetoothScreen {
    fn input(&self) -> Input {
        Input::Keys
    }

    fn event(&mut self, ctx: &mut Context, event: Event, dirty: &mut Dirty) -> Nav {
        match self.mode {
            Mode::Search => self.search_event(ctx, event, dirty),
            Mode::Paired => self.paired_event(ctx, event, dirty),
        }
    }
}

impl BluetoothScreen {
    fn search_event(&mut self, ctx: &mut Context, event: Event, dirty: &mut Dirty) -> Nav {
        let count = self.count;
        match event {
            Event::Key(Key::Minus) if count > 0 => self.list.cursor = (self.list.cursor + 1) % count,
            Event::Key(Key::Plus) if count > 0 => self.list.cursor = (self.list.cursor + count - 1) % count,
            Event::Key(Key::Play) if count > 0 => {
                let device = ctx.bluetooth.devices()[self.list.cursor];
                self.read_devices(ctx);
                if self.connect(ctx, device) {
                    paired(ctx);
                    self.connected = true;
                    return Nav::Close;
                }
            }
            Event::Key(Key::Back) => return Nav::Close,
            _ => {
                // Liste à jour quand un appareil apparaît, et nom qui défile.
                if ctx.bluetooth.devices().len() != self.count {
                    self.read_devices(ctx);
                    self.redraw(ctx, SEARCHING, dirty);
                }
                let now = clock::now_ms();
                if now.wrapping_sub(self.next_step) as i32 >= 0 {
                    self.next_step = now + marquee::STEP_MS;
                    if let Some(name) = &mut self.name {
                        if name.advance() {
                            dirty.add(name.area());
                        }
                    }
                }
                return Nav::Stay;
            }
        }
        self.read_devices(ctx);
        self.redraw(ctx, SEARCHING, dirty);
        Nav::Stay
    }

    fn paired_event(&mut self, ctx: &mut Context, event: Event, dirty: &mut Dirty) -> Nav {
        let Some(device) = self.paired else { return Nav::Close };
        match event {
            Event::Key(Key::Back) => return Nav::Close,
            Event::Key(Key::Play) if ctx.bluetooth.connected().is_some() => {
                if ctx.confirm_over(DISCONNECT_QUESTION, |ctx| render_all(self, &mut ctx.pack)) {
                    ctx.bluetooth.disconnect();
                }
            }
            Event::Key(Key::Play) => {
                self.connect(ctx, device);
            }
            Event::Key(_) => {}
            _ => return Nav::Stay,
        }
        self.redraw(ctx, PAIRED, dirty);
        Nav::Stay
    }
}

/// Liste les appareils trouvés. Lecture en connecte un, Retour sort. Renvoie vrai si un
/// appareil a été connecté : l'origine referme alors aussi le sous-menu Bluetooth.
pub fn search(ctx: &mut Context) -> bool {
    if !ctx.bluetooth.is_on() {
        message(ctx, NOT_ON);
        return false;
    }
    ctx.bluetooth.scan();
    let mut screen = BluetoothScreen::new(ctx, Mode::Search, SEARCHING);
    screen.read_devices(ctx);
    screen.redraw(ctx, SEARCHING, &mut Dirty::new());
    navigator::run(ctx, &mut screen);
    screen.connected
}

/// Montre l'appareil appairé. Lecture le connecte, ou propose de le déconnecter.
pub fn paired(ctx: &mut Context) {
    if !ctx.bluetooth.is_on() {
        return message(ctx, NOT_ON);
    }
    let Some(device) = ctx.bluetooth.paired().copied() else { return message(ctx, NOT_PAIRED) };
    let mut screen = BluetoothScreen::new(ctx, Mode::Paired, PAIRED);
    screen.paired = Some(device);
    screen.names[0] = device.name;
    screen.count = 1;
    navigator::run(ctx, &mut screen);
}
