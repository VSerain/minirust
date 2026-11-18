//! Médiathèque : les rubriques à gauche, et leur contenu à droite.
//!
//! Comme sur le firmware d'origine, le panneau droit montre le contenu de la rubrique
//! dès qu'elle est sous le curseur. Lecture y entre, et chaque niveau s'ouvre de la même
//! façon : artistes, puis « tout jouer » et ses albums, puis les morceaux.
use super::playlist;
use super::player::{self, Exit};
use crate::engine::library::database::{self, Group, Header, Order, Playlist, Track};
use crate::engine::library::scan;
use crate::engine::storage::settings::Origin;
use crate::resources::texts::Label;
use crate::resources::{Image, Pack, Text};
use crate::ui::components::list::{self, Panel, RowState};
use crate::ui::components::marquee::{self, Marquee};
use super::drive_select;
use crate::ui::components::{background, text};
use crate::ui::context::Context;
use crate::ui::theme::{self, VISIBLE_ROWS};
use echo_sdk::{clock, display};
use echo_sdk::keys::Key;

const ICON_LEFT: u16 = 0;
const LABEL_LEFT: u16 = 15;
const LABEL_LEFT_WIDTH: u16 = 103;
const ICON_RIGHT: u16 = 6;
const ICON_RIGHT_TOP: u16 = 5;
const LABEL_RIGHT: u16 = 14;
const LABEL_RIGHT_WIDTH: u16 = 150;
const UNKNOWN: Text = Text(24);
const NO_MUSIC: Text = Text(70);
const UPDATING: Text = Text(108);
const CONTENT_TOP: u16 = 20;
const UPDATE_BAR_X: u16 = 115;
const UPDATE_BAR_Y: u16 = 82;
const UPDATE_TEXT_Y: u16 = 120;
const UPDATE_FRAME_MS: u32 = 200;
const UPDATE_FRAMES: u8 = 4;
const UPDATE_QUESTION: Text = Text(109);
const BLACK: u16 = 0;
/// Temps d'affichage du message quand une rubrique est vide : 2 s, mesuré sur l'origine.
const NO_MUSIC_MS: u32 = 2000;
/// Le firmware d'origine n'a ce texte qu'en chinois.
const PLAY_ALL: &[u8] = b"Tout lire";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    NowPlaying,
    AllTracks,
    Artists,
    Albums,
    Genres,
    Folders,
    Playlists,
    Update,
}

/// Pas de rubrique « Mes favoris » : les favoris sont retirés de ce firmware. Choix voulu.
const SECTIONS: [(Section, Text, Image); 8] = [
    (Section::NowPlaying, Text::NOW_PLAYING, Image::LibraryNowPlaying),
    (Section::AllTracks, Text::ALL_TRACKS, Image::LibraryAll),
    (Section::Artists, Text::ARTISTS, Image::LibraryArtists),
    (Section::Albums, Text::ALBUMS, Image::LibraryAlbums),
    (Section::Genres, Text::GENRES, Image::LibraryGenres),
    (Section::Folders, Text::FOLDERS, Image::LibraryFolders),
    (Section::Playlists, Text::PLAYLISTS, Image::LibraryPlaylists),
    (Section::Update, Text::UPDATE_LIBRARY, Image::LibraryUpdate),
];

/// Ce que montre le panneau droit.
#[derive(Clone, Copy)]
enum Rows {
    /// Une tranche d'un classement.
    Tracks(Order, usize, usize),
    Groups(Order),
    /// « Tout jouer », puis les albums d'un artiste ou d'un genre.
    Albums(Order, Group),
    /// Les listes `.m3u` relevées par la mise à jour.
    Playlists,
    Empty,
}

/// Une ligne : son texte, et son icône de dossier, de liste ou de morceau.
struct Line {
    label: Label,
    folder: bool,
    playlist: bool,
}

/// Nombre d'albums dans une tranche : le classement les range côte à côte.
fn albums_in(order: Order, group: &Group, mut found: impl FnMut(usize, usize, &Label) -> bool) {
    let mut start = group.first;
    let mut name = Label::EMPTY;
    let mut index = 0;
    for position in group.first..group.first + group.count {
        let Some(track) = database::track_at(order, position).and_then(Track::read) else { continue };
        if position == group.first {
            name = track.album;
        } else if track.album.as_slice() != name.as_slice() {
            if !found(index, start, &name) {
                return;
            }
            index += 1;
            start = position;
            name = track.album;
        }
    }
    found(index, start, &name);
}

impl Rows {
    fn len(&self, header: &Header) -> usize {
        match self {
            Rows::Tracks(_, _, count) => *count,
            Rows::Groups(order) => header.groups(*order),
            Rows::Albums(order, group) => {
                let mut count = 1;
                albums_in(*order, group, |_, _, _| {
                    count += 1;
                    true
                });
                count
            }
            Rows::Playlists => header.playlists,
            Rows::Empty => 0,
        }
    }

    /// Tranche de l'album `index` dans `group`.
    fn album_range(order: Order, group: &Group, index: usize) -> (usize, usize) {
        let (mut first, mut end) = (group.first, group.first + group.count);
        let mut started = false;
        albums_in(order, group, |at, start, _| {
            if started {
                end = start;
                return false;
            }
            if at == index {
                first = start;
                started = true;
            }
            true
        });
        (first, end - first)
    }

    fn line(&self, ctx: &mut Context, index: usize) -> Line {
        match self {
            Rows::Tracks(order, first, _) => {
                let track = database::track_at(*order, first + index).and_then(Track::read);
                Line { label: track.map_or(Label::EMPTY, |t| t.name), folder: false, playlist: false }
            }
            Rows::Groups(order) => {
                let name = Group::read(*order, index).map_or(Label::EMPTY, |g| g.name);
                Line { label: if name.is_empty() { ctx.text(UNKNOWN) } else { name }, folder: true, playlist: false }
            }
            Rows::Albums(order, group) => {
                if index == 0 {
                    return Line { label: Label::ascii(PLAY_ALL), folder: true, playlist: false };
                }
                let mut name = Label::EMPTY;
                albums_in(*order, group, |at, _, album| {
                    if at + 1 == index {
                        name = *album;
                        return false;
                    }
                    true
                });
                Line { label: if name.is_empty() { ctx.text(UNKNOWN) } else { name }, folder: true, playlist: false }
            }
            Rows::Playlists => Line { label: Playlist::read(index).map_or(Label::EMPTY, |p| p.name), folder: false, playlist: true },
            Rows::Empty => Line { label: Label::EMPTY, folder: false, playlist: false },
        }
    }
}

fn section_rows(section: Section, header: &Header) -> Rows {
    match section {
        Section::AllTracks => Rows::Tracks(Order::Name, 0, header.tracks),
        Section::Artists => Rows::Groups(Order::Artist),
        Section::Albums => Rows::Groups(Order::Album),
        Section::Genres => Rows::Groups(Order::Genre),
        Section::Playlists => Rows::Playlists,
        _ => Rows::Empty,
    }
}

fn draw_left(ctx: &mut Context, cursor: usize) {
    let first = list::page_start(cursor);
    for (row, index) in (first..SECTIONS.len().min(first + VISIBLE_ROWS)).enumerate() {
        let state = if index == cursor { RowState::Selected } else { RowState::Normal };
        let (_, label, icon) = SECTIONS[index];
        list::draw_empty(&mut ctx.pack, Panel::Left, row, state);
        list::draw_image(&mut ctx.pack, Panel::Left, row, ICON_LEFT, icon);
        let label = ctx.text(label);
        list::append(Panel::Left, row, LABEL_LEFT, label.as_slice(), theme::row_text(index == cursor), LABEL_LEFT_WIDTH);
    }
}

/// Dessine le panneau droit. `cursor` est `None` tant qu'on n'y est pas entré.
fn draw_right(ctx: &mut Context, header: &Header, rows: &Rows, cursor: Option<usize>) {
    let first = list::page_start(cursor.unwrap_or(0));
    for row in 0..VISIBLE_ROWS {
        draw_right_row(ctx, header, rows, first + row, cursor == Some(first + row));
    }
}

/// Une ligne du panneau droit, la ligne `index` de la liste.
fn draw_right_row(ctx: &mut Context, header: &Header, rows: &Rows, index: usize, selected: bool) {
    let row = index - list::page_start(index);
    list::draw_empty(&mut ctx.pack, Panel::Right, row, if selected { RowState::Selected } else { RowState::Normal });
    if index >= rows.len(header) {
        return;
    }
    let line = rows.line(ctx, index);
    let icon = match (line.folder, line.playlist) {
        (true, _) => Image::ListFolder(selected),
        (_, true) => Image::ListPlaylist(selected),
        _ => Image::ListAudio(selected),
    };
    list::draw_image_at(&mut ctx.pack, Panel::Right, row, ICON_RIGHT, ICON_RIGHT_TOP, icon);
    list::append(Panel::Right, row, LABEL_RIGHT, line.label.as_slice(), theme::row_text(selected), LABEL_RIGHT_WIDTH);
}

fn draw(ctx: &mut Context, header: &Header, title: Text, left: usize, rows: &Rows, cursor: Option<usize>) {
    let title = ctx.text(title);
    background::draw(&mut ctx.pack, Image::ListBackground);
    ctx.draw_status(title.as_slice());
    draw_left(ctx, left);
    draw_right(ctx, header, rows, cursor);
}

/// Attend une touche en faisant défiler la ligne choisie.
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

fn start_tracks(ctx: &mut Context, order: Order, first: usize, count: usize, index: usize) {
    let tracks = (first..first + count).filter_map(|position| {
        let id = database::track_at(order, position)?;
        Track::read(id).map(|track| track.place)
    });
    let origin = Origin::Tracks { order: order as u8, first: first as u16, count: count as u16 };
    ctx.player.play(&mut ctx.drives, &mut ctx.settings, tracks, origin, index);
}

/// `redraw` redessine la liste, sous un éventuel message de fichier illisible.
fn play_tracks(ctx: &mut Context, order: Order, first: usize, count: usize, index: usize, redraw: impl FnOnce(&mut Context)) -> bool {
    start_tracks(ctx, order, first, count, index);
    ctx.report_unreadable(redraw);
    open_player(ctx)
}

/// Remet en file ce qui jouait dans la médiathèque, à la reprise.
pub fn resume(ctx: &mut Context, origin: Origin, rank: usize) {
    if let Origin::Tracks { order, first, count } = origin {
        start_tracks(ctx, Order::from_number(order), first as usize, count as usize, rank);
    }
}

/// Retour depuis l'écran de lecture ouvert par l'onglet Lecture : la liste d'où vient le
/// morceau, le curseur dessus, puis la médiathèque.
pub fn back_to_origin(ctx: &mut Context, origin: Origin) {
    let header = Header::load();
    let cursor = ctx.player.counter().0 as usize - 1;
    let Origin::Tracks { order, first, count } = origin else { return run(ctx) };
    let (section, rows) = {
        {
            let order = Order::from_number(order);
            let section = match order {
                Order::Name => Section::AllTracks,
                Order::Artist => Section::Artists,
                Order::Album => Section::Albums,
                Order::Genre => Section::Genres,
            };
            (section, Rows::Tracks(order, first as usize, count as usize))
        }
    };
    let left = SECTIONS.iter().position(|(item, _, _)| *item == section).unwrap_or(0);
    if !browse_from(ctx, &header, SECTIONS[left].1, left, rows, cursor) {
        run(ctx);
    }
}

/// Ouvre l'écran de lecture. Renvoie vrai s'il faut remonter jusqu'à l'accueil.
fn open_player(ctx: &mut Context) -> bool {
    ctx.player.is_active() && matches!(player::run(ctx), Exit::Home)
}

/// Parcourt un niveau du panneau droit. Renvoie vrai s'il faut remonter à l'accueil.
fn browse(ctx: &mut Context, header: &Header, title: Text, left: usize, rows: Rows) -> bool {
    browse_from(ctx, header, title, left, rows, 0)
}

/// Comme `browse`, le curseur placé sur la ligne `start`.
fn browse_from(ctx: &mut Context, header: &Header, title: Text, left: usize, rows: Rows, start: usize) -> bool {
    let count = rows.len(header);
    if count == 0 {
        ctx.message_over(NO_MUSIC, NO_MUSIC_MS, |ctx| draw(ctx, header, title, left, &rows, None));
        return false;
    }
    let mut cursor = start.min(count - 1);
    // Ligne choisie à l'écran, si l'écran est à jour (voir `list::same_page`).
    let mut shown: Option<usize> = None;
    loop {
        match shown {
            Some(previous) if list::same_page(previous, cursor) => {
                if previous != cursor {
                    draw_right_row(ctx, header, &rows, previous, false);
                    draw_right_row(ctx, header, &rows, cursor, true);
                }
            }
            _ => draw(ctx, header, title, left, &rows, Some(cursor)),
        }
        shown = Some(cursor);
        let line = rows.line(ctx, cursor);
        let row = cursor - list::page_start(cursor);
        let mut name = Marquee::new(list::text_zone(Panel::Right, row, LABEL_RIGHT, LABEL_RIGHT_WIDTH), line.label);
        match wait_key(ctx, &mut name) {
            Key::Minus => cursor = (cursor + 1) % count,
            Key::Plus => cursor = (cursor + count - 1) % count,
            Key::Back => return false,
            Key::Play => {
                let redraw = |ctx: &mut Context| draw(ctx, header, title, left, &rows, Some(cursor));
                let home = match rows {
                    Rows::Tracks(order, first, length) => play_tracks(ctx, order, first, length, cursor, redraw),
                    Rows::Playlists => match Playlist::read(cursor) {
                        Some(list) => playlist::run(ctx, list.place, |ctx| draw(ctx, header, title, left, &rows, Some(cursor))),
                        None => false,
                    },
                    Rows::Groups(order @ Order::Album) => {
                        let Some(group) = Group::read(order, cursor) else { continue };
                        browse(ctx, header, title, left, Rows::Tracks(order, group.first, group.count))
                    }
                    Rows::Groups(order) => {
                        let Some(group) = Group::read(order, cursor) else { continue };
                        browse(ctx, header, title, left, Rows::Albums(order, group))
                    }
                    Rows::Albums(order, group) if cursor == 0 => play_tracks(ctx, order, group.first, group.count, 0, redraw),
                    Rows::Albums(order, group) => {
                        let (first, length) = Rows::album_range(order, &group, cursor - 1);
                        browse(ctx, header, title, left, Rows::Tracks(order, first, length))
                    }
                    Rows::Empty => false,
                };
                if home {
                    return true;
                }
                shown = None;
            }
            _ => {}
        }
    }
}

/// Remet la médiathèque à jour si un support a changé. Sans musique en cours, c'est
/// automatique, et l'écran d'actualisation s'affiche dès la vérification : sur une grosse
/// carte, elle prend déjà plusieurs secondes. Avec de la musique, le lecteur vérifie sans
/// rien montrer puis demande, car la mise à jour arrête la lecture.
pub fn refresh_if_outdated(ctx: &mut Context) -> bool {
    if ctx.player.is_active() {
        if !Header::load().is_outdated(&mut ctx.drives) || !ctx.confirm(UPDATE_QUESTION) {
            return false;
        }
        update(ctx);
        return true;
    }
    // Empreinte rapide : rien à montrer tant qu'il n'y a rien à refaire.
    if !Header::load().is_outdated(&mut ctx.drives) {
        ctx.note_activity();
        return false;
    }
    update(ctx);
    true
}

/// La barre animée de l'écran d'actualisation, qui avance tant que le travail avance.
#[derive(Default)]
struct UpdateBar {
    frame: u8,
    next: u32,
}

impl UpdateBar {
    fn tick(&mut self, pack: &mut Pack) {
        let now = clock::now_ms();
        if now.wrapping_sub(self.next) as i32 >= 0 {
            self.next = now + UPDATE_FRAME_MS;
            pack.draw(Image::UpdateBar(self.frame), UPDATE_BAR_X, UPDATE_BAR_Y);
            self.frame = (self.frame + 1) % UPDATE_FRAMES;
        }
    }
}

fn draw_updating(ctx: &mut Context) {
    let (title, label) = (ctx.text(Text::LIBRARY), ctx.text(UPDATING));
    background::draw(&mut ctx.pack, Image::ListBackground);
    ctx.draw_status(title.as_slice());
    display::fill(0, CONTENT_TOP, display::WIDTH, display::HEIGHT - CONTENT_TOP, BLACK);
    text::draw_centered(0, display::WIDTH, UPDATE_TEXT_Y, label.as_slice(), theme::palette().text);
}

fn update(ctx: &mut Context) -> Header {
    ctx.player.stop();
    draw_updating(ctx);
    let mut bar = UpdateBar::default();
    let pack = &mut ctx.pack;
    let header = scan::update(&mut ctx.drives, || bar.tick(pack));
    ctx.note_activity();
    header
}

pub fn run(ctx: &mut Context) {
    let mut header = Header::load();
    let mut cursor = 0;
    loop {
        let (section, title, _) = SECTIONS[cursor];
        let rows = section_rows(section, &header);
        draw(ctx, &header, Text::LIBRARY, cursor, &rows, None);
        match ctx.wait_key() {
            Key::Minus => cursor = (cursor + 1) % SECTIONS.len(),
            Key::Plus => cursor = (cursor + SECTIONS.len() - 1) % SECTIONS.len(),
            Key::Back => return,
            Key::Play => match section {
                Section::NowPlaying => {
                    if open_player(ctx) {
                        return;
                    }
                }
                Section::Update => {
                    header = update(ctx);
                    cursor = 0;
                }
                Section::Folders => drive_select::run(ctx),
                _ => {
                    if browse(ctx, &header, title, cursor, rows) {
                        return;
                    }
                }
            },
            _ => {}
        }
    }
}
