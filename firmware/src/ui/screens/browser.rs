//! Explorateur : contenu d'un dossier, avec entrée dans les sous-dossiers.
use super::drive_select;
use super::playlist;
use super::player::{self, Exit};
use crate::engine::library::database::TrackRef;
use crate::engine::storage::fat::Entry;
use crate::engine::storage::folder::{Folder, Kind};
use crate::engine::storage::location::Location;
use crate::resources::texts::Label;
use crate::resources::Image;
use crate::ui::components::list::{self, Panel, RowState};
use crate::ui::components::marquee::{self, Marquee};
use crate::ui::context::Context;
use crate::ui::theme::{self, VISIBLE_ROWS};
use echo_sdk::clock;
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

fn draw_row(ctx: &mut Context, location: &Location, folder: &Folder, row: usize, index: usize, cursor: usize) {
    let selected = index == cursor;
    let state = if selected { RowState::Selected } else { RowState::Normal };
    list::draw_empty(&mut ctx.pack, Panel::Right, row, state);
    let Some(kind) = folder.kind(index) else { return };
    let entry = entry(ctx, location, folder, index);
    list::draw_image_at(&mut ctx.pack, Panel::Right, row, ICON_OFFSET, ICON_TOP, icon(kind, selected));
    list::append(Panel::Right, row, NAME_OFFSET, entry.name(), theme::row_text(selected), NAME_WIDTH);
}

/// Nom de la ligne choisie, qui défile s'il est trop long.
fn selected_name(ctx: &mut Context, location: &Location, folder: &Folder, cursor: usize) -> Marquee {
    let mut label = Label::EMPTY;
    for c in entry(ctx, location, folder, cursor).name() {
        label.push(*c);
    }
    let row = cursor - list::page_start(cursor);
    Marquee::new(list::text_zone(Panel::Right, row, NAME_OFFSET, NAME_WIDTH), label)
}

/// Attend une touche, en faisant défiler le nom choisi.
fn wait_key(ctx: &mut Context, name: &mut Marquee) -> Key {
    let mut next = clock::now_ms() + marquee::STEP_MS;
    loop {
        if let Some(key) = ctx.key() {
            return key;
        }
        let now = clock::now_ms();
        if now.wrapping_sub(next) as i32 >= 0 {
            next = now + marquee::STEP_MS;
            name.step(&mut ctx.pack);
        }
    }
}

fn draw_files(ctx: &mut Context, location: &Location, folder: &Folder, cursor: usize) {
    // Dossier vide : le firmware d'origine laisse le panneau vide, sans message ni ligne choisie.
    if folder.len() == 0 {
        for row in 0..VISIBLE_ROWS {
            list::draw_empty(&mut ctx.pack, Panel::Right, row, RowState::Normal);
        }
        return;
    }
    let first = list::page_start(cursor);
    for row in 0..VISIBLE_ROWS {
        draw_row(ctx, location, folder, row, first + row, cursor);
    }
}

/// Déplace la sélection : deux lignes dans la même page, la page entière sinon.
fn step(ctx: &mut Context, location: &Location, folder: &Folder, previous: usize, cursor: usize) {
    if !list::same_page(previous, cursor) {
        return draw_files(ctx, location, folder, cursor);
    }
    let first = list::page_start(cursor);
    draw_row(ctx, location, folder, previous - first, previous, cursor);
    draw_row(ctx, location, folder, cursor - first, cursor, cursor);
}

fn redraw(ctx: &mut Context, location: &Location, folder: &Folder, cursor: usize) {
    drive_select::draw_frame(ctx, drive_select::drive_name(location.drive), location.drive);
    draw_files(ctx, location, folder, cursor);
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
pub fn run(ctx: &mut Context, mut location: Location) -> Flow {
    let mut folder = ctx.load_folder(location.drive, location.cluster());
    let mut cursor = start_cursor(ctx, &folder, location.current().cursor);
    redraw(ctx, &location, &folder, cursor);
    loop {
        let count = folder.len();
        let mut name = selected_name(ctx, &location, &folder, cursor);
        match wait_key(ctx, &mut name) {
            Key::Minus if count > 0 => {
                let previous = cursor;
                cursor = (cursor + 1) % count;
                step(ctx, &location, &folder, previous, cursor);
            }
            Key::Plus if count > 0 => {
                let previous = cursor;
                cursor = (cursor + count - 1) % count;
                step(ctx, &location, &folder, previous, cursor);
            }
            Key::Play => match folder.kind(cursor) {
                Some(Kind::Directory) => {
                    let Some(entry) = ctx.drives.volume(location.drive).and_then(|volume| folder.get(volume, cursor)) else { continue };
                    location.current().cursor = cursor;
                    if location.enter(entry.cluster) {
                        folder = ctx.load_folder(location.drive, entry.cluster);
                        cursor = 0;
                    }
                    redraw(ctx, &location, &folder, cursor);
                }
                Some(Kind::Audio) => {
                    location.current().cursor = cursor;
                    ctx.play_from_folder(&folder, location, cursor);
                    ctx.report_unreadable(|ctx| redraw(ctx, &location, &folder, cursor));
                    if ctx.player.is_active() {
                        if let Exit::Home = player::run(ctx) {
                            return Flow::Home;
                        }
                    }
                    folder = ctx.load_folder(location.drive, location.cluster());
                    cursor = start_cursor(ctx, &folder, cursor);
                    redraw(ctx, &location, &folder, cursor);
                }
                // La liste s'ouvre sur ses titres, dans le panneau droit.
                Some(Kind::Playlist) => {
                    let Some(entry) = ctx.drives.volume(location.drive).and_then(|volume| folder.get(volume, cursor)) else { continue };
                    let place = TrackRef { drive: location.drive, folder: folder.cluster(), offset: entry.offset };
                    let drive = location.drive;
                    if playlist::run(ctx, place, |ctx| drive_select::draw_frame(ctx, drive_select::drive_name(drive), drive)) {
                        return Flow::Home;
                    }
                    // La liste a emprunté la mémoire du dossier.
                    folder = ctx.load_folder(location.drive, location.cluster());
                    redraw(ctx, &location, &folder, cursor);
                }
                None => {}
            },
            // Menu remonte comme Retour, comme l'origine sur un dossier. Sur un fichier, l'origine
            // ouvre un menu pour ajouter aux favoris ou supprimer : retirés de ce firmware à la
            // demande de l'utilisateur. Choix voulu.
            Key::Back | Key::Menu => {
                if !location.leave() {
                    return Flow::Back;
                }
                folder = ctx.load_folder(location.drive, location.cluster());
                cursor = start_cursor(ctx, &folder, location.current().cursor);
                redraw(ctx, &location, &folder, cursor);
            }
            _ => {}
        }
    }
}
