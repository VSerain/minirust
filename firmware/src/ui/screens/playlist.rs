//! Contenu d'une liste `.m3u` : « Aléatoire » en première ligne, puis les titres.
//!
//! Le firmware d'origine lance la liste dès qu'on l'ouvre. Ici, on montre d'abord ses
//! morceaux, par leur titre : Lecture sur un titre joue la liste à partir de lui, Lecture sur
//! « Aléatoire » la joue dans le désordre. Choix voulu.
use super::player::{self, Exit};
use crate::engine::codecs::format::Format;
use crate::engine::library::database::TrackRef;
use crate::engine::library::m3u;
use crate::engine::playback::playlist::random;
use crate::engine::storage::folder;
use crate::engine::storage::settings::Origin;
use crate::engine::tags::Tags;
use crate::resources::texts::Label;
use crate::resources::{Image, Text};
use crate::resources::Pack;
use crate::ui::components::list::{self, ListLayer, ListView, Panel, RowState, Rows};
use crate::ui::context::Context;
use crate::ui::navigator::{self, Event, Input, Nav, Screen};
use crate::ui::render::{render_all, Component, Dirty, Layers};
use echo_sdk::display::Rect;
use crate::ui::theme::{self, VISIBLE_ROWS};
use echo_sdk::keys::Key;

/// Morceaux gardés d'une liste : au-delà, ils sont ignorés.
const MAX_TRACKS: usize = 4096;
const SHUFFLE: Text = Text(242);
const ICON_OFFSET: u16 = 6;
const ICON_TOP: u16 = 5;
const LABEL_OFFSET: u16 = 14;
const LABEL_WIDTH: u16 = 150;

/// Les morceaux de la liste ouverte, dans la mémoire empruntée au dossier de l'explorateur :
/// celui-ci relit son dossier en revenant.
fn tracks() -> &'static mut [TrackRef] {
    let (memory, bytes) = folder::borrow_memory();
    const _: () = assert!(core::mem::align_of::<TrackRef>() <= 4);
    let count = (bytes / core::mem::size_of::<TrackRef>()).min(MAX_TRACKS);
    unsafe { core::slice::from_raw_parts_mut(memory as *mut TrackRef, count) }
}

/// Lit la liste `place` et renvoie son nombre de morceaux.
fn load(ctx: &mut Context, place: TrackRef) -> usize {
    let Some(volume) = ctx.drives.volume(place.drive) else { return 0 };
    let Some(entry) = volume.entry_at(place.folder, place.offset) else { return 0 };
    let mut count = 0;
    m3u::load(volume, place.drive, place.folder, &entry, |track| {
        if count < MAX_TRACKS {
            tracks()[count] = track;
            count += 1;
        }
    });
    count
}

/// Titre d'un morceau : ses tags, ou son nom de fichier sans extension.
fn title(ctx: &mut Context, track: TrackRef) -> Label {
    let Some(volume) = ctx.drives.volume(track.drive) else { return Label::EMPTY };
    let Some(entry) = volume.entry_at(track.folder, track.offset) else { return Label::EMPTY };
    match Format::of(&entry) {
        Some(format) => Tags::read(&entry, volume, format).title,
        None => Label::EMPTY,
    }
}

/// Panneau droit : « Aléatoire », puis un titre par ligne.
fn draw_rows(ctx: &mut Context, count: usize, cursor: usize) {
    let first = list::page_start(cursor);
    for index in first..first + VISIBLE_ROWS {
        draw_row(ctx, count, index, index == cursor);
    }
}

/// La ligne `index` de la liste, dans sa page.
fn draw_row(ctx: &mut Context, count: usize, index: usize, selected: bool) {
    let row = index - list::page_start(index);
    list::draw_empty(&mut ctx.pack, Panel::Right, row, if selected { RowState::Selected } else { RowState::Normal });
    let label = match index {
        0 => ctx.text(SHUFFLE),
        _ if index <= count => title(ctx, tracks()[index - 1]),
        _ => return,
    };
    list::draw_image_at(&mut ctx.pack, Panel::Right, row, ICON_OFFSET, ICON_TOP, Image::ListAudio(selected));
    list::append(Panel::Right, row, LABEL_OFFSET, label.as_slice(), theme::row_text(selected), LABEL_WIDTH);
}

/// Mélange les morceaux chargés, pour « Aléatoire ».
fn shuffle(count: usize) {
    for last in (1..count).rev() {
        let other = random() as usize % (last + 1);
        tracks().swap(last, other);
    }
}

/// Ouvre la liste `place`. `frame` dessine l'écran autour du panneau droit. Renvoie vrai
/// s'il faut remonter à l'accueil.
pub fn run(ctx: &mut Context, place: TrackRef, frame: impl Fn(&mut Context)) -> bool {
    let mut count = load(ctx, place);
    let mut cursor = 0;
    let rows = count + 1;
    frame(ctx);
    // Ligne choisie à l'écran ; `None` : le panneau entier est à redessiner.
    let mut shown: Option<usize> = None;
    loop {
        match shown {
            Some(previous) if list::same_page(previous, cursor) => {
                if previous != cursor {
                    draw_row(ctx, count, previous, false);
                    draw_row(ctx, count, cursor, true);
                }
            }
            _ => draw_rows(ctx, count, cursor),
        }
        shown = Some(cursor);
        match ctx.wait_key() {
            Key::Minus => cursor = (cursor + 1) % rows,
            Key::Plus => cursor = (cursor + rows - 1) % rows,
            Key::Back => return false,
            Key::Play if count > 0 => {
                let start = if cursor == 0 {
                    shuffle(count);
                    0
                } else {
                    cursor - 1
                };
                let origin = Origin::Playlist { folder: place.folder, offset: place.offset };
                ctx.player.play(&mut ctx.drives, &mut ctx.settings, tracks()[..count].iter().copied(), origin, start);
                ctx.report_unreadable(|ctx| {
                    frame(ctx);
                    draw_rows(ctx, count, cursor);
                });
                if ctx.player.is_active() && matches!(player::run(ctx), Exit::Home) {
                    return true;
                }
                // Après « Aléatoire », la liste reprend son ordre.
                count = load(ctx, place);
                frame(ctx);
                shown = None;
            }
            _ => {}
        }
    }
}

/// Le cadre autour de la liste : l'écran qui l'ouvre, porté sur le moteur de rendu. Il se
/// remet à jour (volume, lecture) après l'écran de lecture.
pub trait Frame: Layers {
    fn refresh(&mut self, ctx: &Context);
}

impl Frame for super::drive_select::DrivesFrame {
    fn refresh(&mut self, ctx: &Context) {
        super::drive_select::DrivesFrame::refresh(self, ctx);
    }
}

/// Titres de la page affichée, lus d'avance.
struct Titles<'a> {
    first: usize,
    labels: &'a [Label; VISIBLE_ROWS],
    count: usize,
}

impl Rows for Titles<'_> {
    fn count(&self) -> usize {
        self.count
    }

    fn draw(&self, pack: &mut Pack, panel: Panel, row: usize, index: usize, selected: bool) {
        list::draw_image_at(pack, panel, row, ICON_OFFSET, ICON_TOP, Image::ListAudio(selected));
        list::append(panel, row, LABEL_OFFSET, self.labels[index - self.first].as_slice(), theme::row_text(selected), LABEL_WIDTH);
    }
}

struct PlaylistScreen<'a> {
    frame: &'a mut dyn Frame,
    place: TrackRef,
    count: usize,
    list: ListView,
    first: usize,
    labels: [Label; VISIBLE_ROWS],
    home: bool,
}

impl PlaylistScreen<'_> {
    /// « Aléatoire », puis les titres de la page du curseur.
    fn load_page(&mut self, ctx: &mut Context) {
        self.first = list::page_start(self.list.cursor);
        for row in 0..VISIBLE_ROWS {
            let index = self.first + row;
            self.labels[row] = match index {
                0 => ctx.text(SHUFFLE),
                _ if index <= self.count => title(ctx, tracks()[index - 1]),
                _ => Label::EMPTY,
            };
        }
    }
}

impl Layers for PlaylistScreen<'_> {
    fn layers(&self, visit: &mut dyn FnMut(&dyn Component)) {
        self.frame.layers(visit);
        visit(&ListLayer { view: &self.list, rows: &Titles { first: self.first, labels: &self.labels, count: self.count + 1 } });
    }
}

impl Screen for PlaylistScreen<'_> {
    fn input(&self) -> Input {
        Input::Keys
    }

    fn event(&mut self, ctx: &mut Context, event: Event, dirty: &mut Dirty) -> Nav {
        let rows = self.count + 1;
        let cursor = self.list.cursor;
        let next = match event {
            Event::Key(Key::Minus) => (cursor + 1) % rows,
            Event::Key(Key::Plus) => (cursor + rows - 1) % rows,
            Event::Key(Key::Back) => return Nav::Close,
            Event::Key(Key::Play) if self.count > 0 => {
                let start = if cursor == 0 {
                    shuffle(self.count);
                    0
                } else {
                    cursor - 1
                };
                let origin = Origin::Playlist { folder: self.place.folder, offset: self.place.offset };
                ctx.player.play(&mut ctx.drives, &mut ctx.settings, tracks()[..self.count].iter().copied(), origin, start);
                ctx.report_unreadable(|ctx| render_all(&*self, &mut ctx.pack));
                if ctx.player.is_active() && matches!(player::run(ctx), Exit::Home) {
                    self.home = true;
                    return Nav::Close;
                }
                // Après « Aléatoire », la liste reprend son ordre.
                self.count = load(ctx, self.place);
                self.frame.refresh(ctx);
                self.load_page(ctx);
                dirty.add(Rect::SCREEN);
                return Nav::Stay;
            }
            _ => return Nav::Stay,
        };
        let same_page = list::same_page(cursor, next);
        self.list.move_to(next, dirty);
        if !same_page {
            self.load_page(ctx);
        }
        Nav::Stay
    }
}

/// Ouvre la liste `place` par-dessus `frame`, un écran porté sur le moteur de rendu.
/// Renvoie vrai s'il faut remonter à l'accueil.
pub fn run_over(ctx: &mut Context, place: TrackRef, frame: &mut dyn Frame) -> bool {
    let count = load(ctx, place);
    let mut screen = PlaylistScreen { frame, place, count, list: ListView::new(Panel::Right, 0), first: 0, labels: [Label::EMPTY; VISIBLE_ROWS], home: false };
    screen.load_page(ctx);
    navigator::run(ctx, &mut screen);
    screen.home
}
