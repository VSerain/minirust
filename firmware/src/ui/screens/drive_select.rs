//! Choix du support, avant d'entrer dans l'explorateur. Porté sur le moteur de rendu.
use super::browser::{self, Flow};
use crate::resources::{Image, Text};
use crate::engine::storage::drives::Drive;
use crate::engine::storage::location::Location;
use crate::resources::texts::Label;
use crate::resources::Pack;
use crate::ui::components::background::Backdrop;
use crate::ui::components::list::{self, ListLayer, ListView, Panel, RowState, Rows};
use crate::ui::components::status_bar::StatusBar;
use crate::ui::context::Context;
use crate::ui::navigator::{self, Event, Input, Nav, Screen};
use crate::ui::render::{Component, Dirty, Layers};
use crate::ui::theme::{self, MUTED};
use echo_sdk::display::Rect;
use echo_sdk::keys::Key;

const DRIVE_ICON_OFFSET: u16 = 0;
const DRIVE_ICON_TOP: u16 = 1;
const DRIVE_NAME_OFFSET: u16 = 15;
const DRIVE_NAME_WIDTH: u16 = 103;

const DRIVES: [(Drive, Text); 2] = [(Drive::Internal, Text::DRIVE_FLASH), (Drive::Card, Text::DRIVE_CARD)];

pub fn drive_name(drive: Drive) -> Text {
    DRIVES.iter().find(|(d, _)| *d == drive).map_or(Text::DRIVE_FLASH, |(_, name)| *name)
}

/// Les supports, dans le panneau gauche.
struct DriveRows<'a> {
    names: &'a [Label; 2],
    count: usize,
}

impl Rows for DriveRows<'_> {
    fn count(&self) -> usize {
        self.count
    }

    fn draw(&self, pack: &mut Pack, panel: Panel, row: usize, index: usize, selected: bool) {
        list::draw_image_at(pack, panel, row, DRIVE_ICON_OFFSET, DRIVE_ICON_TOP, Image::DriveIcon);
        list::append(panel, row, DRIVE_NAME_OFFSET, self.names[index].as_slice(), theme::row_text(selected), DRIVE_NAME_WIDTH);
    }
}

/// Cadre commun au choix du support, à l'explorateur et aux listes de lecture ouvertes
/// depuis lui : fond, barre d'état et supports à gauche, le choisi en surbrillance.
pub struct DrivesFrame {
    backdrop: Backdrop,
    status: StatusBar,
    pub list: ListView,
    names: [Label; 2],
    count: usize,
}

impl DrivesFrame {
    pub fn new(ctx: &mut Context, title: Text, selected: Drive) -> DrivesFrame {
        let mut frame = DrivesFrame {
            backdrop: Backdrop(Image::ListBackground),
            status: StatusBar { volume: 0, title: ctx.text(title), playing: false },
            list: ListView::new(Panel::Left, DRIVES.iter().position(|(d, _)| *d == selected).unwrap_or(0)),
            names: DRIVES.map(|(_, name)| ctx.text(name)),
            count: 1,
        };
        frame.refresh(ctx);
        frame
    }

    /// Reprend ce qui a pu changer pendant un autre écran : volume, lecture, carte.
    pub fn refresh(&mut self, ctx: &Context) {
        self.status.volume = ctx.settings.volume;
        self.status.playing = ctx.player.is_active();
        self.count = if ctx.drives.card_inserted() { DRIVES.len() } else { 1 };
    }
}

impl Layers for DrivesFrame {
    fn layers(&self, visit: &mut dyn FnMut(&dyn Component)) {
        visit(&self.backdrop);
        visit(&self.status);
        // Sans carte, seule la mémoire interne est listée : si la carte était choisie, rien
        // n'est surligné, comme avant.
        visit(&ListLayer { view: &self.list, rows: &DriveRows { names: &self.names, count: self.count } });
    }
}

/// « Pas de carte », en haut du panneau droit.
struct Message {
    label: Option<Label>,
}

impl Component for Message {
    fn area(&self) -> Rect {
        if self.label.is_some() { ListView::new(Panel::Right, 0).row_area(0) } else { Rect::default() }
    }

    fn draw(&self, pack: &mut Pack) {
        if let Some(label) = &self.label {
            list::draw_row(pack, Panel::Right, 0, label.as_slice(), MUTED, RowState::Normal);
        }
    }
}

struct DriveScreen {
    frame: DrivesFrame,
    message: Message,
}

impl Layers for DriveScreen {
    fn layers(&self, visit: &mut dyn FnMut(&dyn Component)) {
        self.frame.layers(visit);
        visit(&self.message);
    }
}

impl Screen for DriveScreen {
    fn input(&self) -> Input {
        Input::Keys
    }

    fn event(&mut self, ctx: &mut Context, event: Event, dirty: &mut Dirty) -> Nav {
        let Event::Key(key) = event else { return Nav::Stay };
        match key {
            Key::Minus | Key::Plus if ctx.drives.card_inserted() => {
                dirty.add(self.message.area());
                self.message.label = None;
                let cursor = self.frame.list.cursor ^ 1;
                self.frame.list.move_to(cursor, dirty);
            }
            Key::Play => {
                let drive = DRIVES[self.frame.list.cursor].0;
                match ctx.drives.volume(drive).map(|volume| volume.root()) {
                    Some(root) => {
                        if let Flow::Home = browser::run(ctx, Location::new(drive, root)) {
                            return Nav::Close;
                        }
                        // L'explorateur a peint tout l'écran.
                        self.message.label = None;
                        self.frame.refresh(ctx);
                        dirty.add(Rect::SCREEN);
                    }
                    None => {
                        self.message.label = Some(ctx.text(Text::NO_CARD));
                        dirty.add(self.message.area());
                    }
                }
            }
            Key::Back => return Nav::Close,
            _ => {}
        }
        Nav::Stay
    }
}

pub fn run(ctx: &mut Context) {
    let frame = DrivesFrame::new(ctx, Text::BROWSE_FILES, DRIVES[0].0);
    navigator::run(ctx, &mut DriveScreen { frame, message: Message { label: None } });
}
