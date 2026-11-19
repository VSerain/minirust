//! Explorateur : contenu d'un dossier, avec entrée dans les sous-dossiers. Porté sur le
//! moteur de rendu.
use super::drive_select;
use super::playlist;
use super::player::{self, Exit};
use crate::engine::library::database::TrackRef;
use crate::engine::storage::fat::Entry;
use crate::engine::storage::folder::{Folder, Kind};
use crate::engine::storage::location::Location;
use crate::resources::texts::Label;
use crate::resources::Image;
use crate::resources::Pack;
use crate::ui::components::list::{self, ListLayer, ListView, Panel, Rows};
use crate::ui::components::marquee::{self, Marquee};
use crate::ui::context::Context;
use crate::ui::navigator::{self, Event, Input, Nav, Screen};
use crate::ui::render::{render_all, Component, Dirty, Layers};
use crate::ui::theme::{self, VISIBLE_ROWS};
use drive_select::DrivesFrame;
use echo_sdk::clock;
use echo_sdk::display::Rect;
use echo_sdk::keys::Key;

const ICON_OFFSET: u16 = 6;
const ICON_TOP: u16 = 5;
const NAME_OFFSET: u16 = 14;
const NAME_WIDTH: u16 = 150;

/// Comment on a quitté la liste.
pub enum Flow {
    Back,
    Home,
}

fn icon(kind: Kind, selected: bool) -> Image {
    match kind {
        Kind::Directory => Image::ListFolder(selected),
        Kind::Audio => Image::ListAudio(selected),
        Kind::Playlist => Image::ListPlaylist(selected),
    }
}

fn entry(ctx: &mut Context, location: &Location, folder: &Folder, index: usize) -> Entry {
    ctx.drives.volume(location.drive).and_then(|volume| folder.get(volume, index)).unwrap_or(Entry::EMPTY)
}

fn label_of(name: &[u16]) -> Label {
    let mut label = Label::EMPTY;
    for c in name {
        label.push(*c);
    }
    label
}

/// Une ligne de la page affichée, lue d'avance : un composant ne lit rien en se dessinant.
#[derive(Clone, Copy)]
struct FileRow {
    kind: Option<Kind>,
    name: Label,
}

const NO_ROW: FileRow = FileRow { kind: None, name: Label::EMPTY };

struct FileRows<'a> {
    first: usize,
    rows: &'a [FileRow; VISIBLE_ROWS],
    count: usize,
}

impl Rows for FileRows<'_> {
    fn count(&self) -> usize {
        self.count
    }

    fn draw(&self, pack: &mut Pack, panel: Panel, row: usize, index: usize, selected: bool) {
        let file = &self.rows[index - self.first];
        let Some(kind) = file.kind else { return };
        list::draw_image_at(pack, panel, row, ICON_OFFSET, ICON_TOP, icon(kind, selected));
        list::append(panel, row, NAME_OFFSET, file.name.as_slice(), theme::row_text(selected), NAME_WIDTH);
    }
}

/// Nom de la ligne choisie, qui défile s'il est trop long. Il ne se dessine qu'à partir de
/// son premier pas : avant, la ligne garde sa barre de sélection d'origine sous le texte.
struct Scrolling {
    marquee: Marquee,
    started: bool,
}

impl Component for Scrolling {
    fn area(&self) -> Rect {
        if self.started { self.marquee.area() } else { Rect::default() }
    }

    fn draw(&self, pack: &mut Pack) {
        self.marquee.draw(pack);
    }
}

struct BrowserScreen {
    frame: DrivesFrame,
    files: ListView,
    first: usize,
    page: [FileRow; VISIBLE_ROWS],
    location: Location,
    folder: Folder,
    name: Scrolling,
    next_step: u32,
    home: bool,
}

impl BrowserScreen {
    /// Relit les lignes de la page du curseur.
    fn load_page(&mut self, ctx: &mut Context) {
        self.first = list::page_start(self.files.cursor);
        for row in 0..VISIBLE_ROWS {
            let index = self.first + row;
            self.page[row] = match self.folder.kind(index) {
                Some(kind) => FileRow { kind: Some(kind), name: label_of(entry(ctx, &self.location, &self.folder, index).name()) },
                None => NO_ROW,
            };
        }
    }

    /// Le nom choisi repart du début, et son défilement d'un pas plus tard.
    fn restart_name(&mut self) {
        let cursor = self.files.cursor;
        let label = if cursor >= self.first && cursor < self.first + VISIBLE_ROWS { self.page[cursor - self.first].name } else { Label::EMPTY };
        let row = cursor - list::page_start(cursor);
        self.name = Scrolling { marquee: Marquee::new(list::text_zone(Panel::Right, row, NAME_OFFSET, NAME_WIDTH), label), started: false };
        self.next_step = clock::now_ms() + marquee::STEP_MS;
    }

    /// Recharge le dossier en cours, place le curseur, et tout est à redessiner.
    fn reload(&mut self, ctx: &mut Context, cursor: usize, dirty: &mut Dirty) {
        self.folder = ctx.load_folder(self.location.drive, self.location.cluster());
        self.show(ctx, cursor, dirty);
    }

    fn show(&mut self, ctx: &mut Context, cursor: usize, dirty: &mut Dirty) {
        self.files.cursor = cursor;
        self.frame.refresh(ctx);
        self.load_page(ctx);
        dirty.add(Rect::SCREEN);
    }

    fn move_to(&mut self, ctx: &mut Context, cursor: usize, dirty: &mut Dirty) {
        let same_page = list::same_page(self.files.cursor, cursor);
        self.files.move_to(cursor, dirty);
        if !same_page {
            self.load_page(ctx);
        }
    }

    fn play(&mut self, ctx: &mut Context, dirty: &mut Dirty) -> Nav {
        let cursor = self.files.cursor;
        match self.folder.kind(cursor) {
            Some(Kind::Directory) => {
                let Some(entry) = ctx.drives.volume(self.location.drive).and_then(|volume| self.folder.get(volume, cursor)) else { return Nav::Stay };
                self.location.current().cursor = cursor;
                if self.location.enter(entry.cluster) {
                    self.folder = ctx.load_folder(self.location.drive, entry.cluster);
                    self.show(ctx, 0, dirty);
                } else {
                    self.show(ctx, cursor, dirty);
                }
            }
            Some(Kind::Audio) => {
                self.location.current().cursor = cursor;
                ctx.play_from_folder(&self.folder, self.location, cursor);
                ctx.report_unreadable(|ctx| render_all(&*self, &mut ctx.pack));
                if ctx.player.is_active() {
                    if let Exit::Home = player::run(ctx) {
                        self.home = true;
                        return Nav::Close;
                    }
                }
                self.folder = ctx.load_folder(self.location.drive, self.location.cluster());
                let cursor = start_cursor(ctx, &self.folder, cursor);
                self.show(ctx, cursor, dirty);
            }
            // La liste s'ouvre sur ses titres, dans le panneau droit.
            Some(Kind::Playlist) => {
                let Some(entry) = ctx.drives.volume(self.location.drive).and_then(|volume| self.folder.get(volume, cursor)) else { return Nav::Stay };
                let place = TrackRef { drive: self.location.drive, folder: self.folder.cluster(), offset: entry.offset };
                if playlist::run_over(ctx, place, &mut self.frame) {
                    self.home = true;
                    return Nav::Close;
                }
                // La liste a emprunté la mémoire du dossier.
                self.reload(ctx, cursor, dirty);
            }
            None => {}
        }
        Nav::Stay
    }
}

impl Layers for BrowserScreen {
    fn layers(&self, visit: &mut dyn FnMut(&dyn Component)) {
        self.frame.layers(visit);
        visit(&ListLayer { view: &self.files, rows: &FileRows { first: self.first, rows: &self.page, count: self.folder.len() } });
        visit(&self.name);
    }
}

impl Screen for BrowserScreen {
    fn input(&self) -> Input {
        Input::Keys
    }

    fn event(&mut self, ctx: &mut Context, event: Event, dirty: &mut Dirty) -> Nav {
        let count = self.folder.len();
        let key = match event {
            Event::Key(key) => key,
            _ => {
                let now = clock::now_ms();
                if now.wrapping_sub(self.next_step) as i32 >= 0 {
                    self.next_step = now + marquee::STEP_MS;
                    if self.name.marquee.advance() {
                        self.name.started = true;
                        dirty.add(self.name.area());
                    }
                }
                return Nav::Stay;
            }
        };
        let nav = match key {
            Key::Minus if count > 0 => {
                self.move_to(ctx, (self.files.cursor + 1) % count, dirty);
                Nav::Stay
            }
            Key::Plus if count > 0 => {
                self.move_to(ctx, (self.files.cursor + count - 1) % count, dirty);
                Nav::Stay
            }
            Key::Play => self.play(ctx, dirty),
            // Menu remonte comme Retour, comme l'origine sur un dossier. Sur un fichier,
            // l'origine ouvre un menu pour ajouter aux favoris ou supprimer : retirés de ce
            // firmware à la demande de l'utilisateur. Choix voulu.
            Key::Back | Key::Menu => {
                if !self.location.leave() {
                    return Nav::Close;
                }
                self.folder = ctx.load_folder(self.location.drive, self.location.cluster());
                let cursor = start_cursor(ctx, &self.folder, self.location.current().cursor);
                self.show(ctx, cursor, dirty);
                Nav::Stay
            }
            _ => Nav::Stay,
        };
        // Comme avant : chaque touche relance le nom choisi depuis le début. Ce qui est
        // affiché ne change pas tant qu'il n'a pas avancé d'un pas.
        self.restart_name();
        nav
    }
}

/// Curseur à l'ouverture d'un dossier : sur le morceau en cours s'il est dedans.
fn start_cursor(ctx: &Context, folder: &Folder, wanted: usize) -> usize {
    let track = ctx.player.current();
    if ctx.player.is_active() && track.folder == folder.cluster() {
        return folder.index_of(track.offset).unwrap_or(wanted);
    }
    wanted
}

/// Parcourt les dossiers à partir de `location`.
pub fn run(ctx: &mut Context, location: Location) -> Flow {
    let folder = ctx.load_folder(location.drive, location.cluster());
    let mut screen = BrowserScreen {
        frame: DrivesFrame::new(ctx, drive_select::drive_name(location.drive), location.drive),
        files: ListView::new(Panel::Right, 0),
        first: 0,
        page: [NO_ROW; VISIBLE_ROWS],
        location,
        folder,
        name: Scrolling { marquee: Marquee::new(list::text_zone(Panel::Right, 0, NAME_OFFSET, NAME_WIDTH), Label::EMPTY), started: false },
        next_step: 0,
        home: false,
    };
    let cursor = start_cursor(ctx, &screen.folder, screen.location.current().cursor);
    screen.show(ctx, cursor, &mut Dirty::new());
    screen.restart_name();
    navigator::run(ctx, &mut screen);
    if screen.home { Flow::Home } else { Flow::Back }
}
