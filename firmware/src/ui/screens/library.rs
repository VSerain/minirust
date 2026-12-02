//! Médiathèque : les rubriques à gauche, et leur contenu à droite.
//!
//! Comme sur le firmware d'origine, le panneau droit montre le contenu de la rubrique
//! dès qu'elle est sous le curseur. Lecture y entre, et chaque niveau s'ouvre de la même
//! façon : artistes, puis « tout jouer » et ses albums, puis les morceaux.
//!
//! Chaque liste de morceaux, et la page d'un artiste ou d'un genre, commence par
//! « Aléatoire », comme les listes `.m3u` : elle joue tout dans le désordre. Pas sur
//! l'origine. Choix voulu.
//!
//! Portée sur le moteur de rendu : les niveaux ouverts forment une pile dans un seul écran,
//! et les lignes de la page affichée sont lues d'avance.
use super::playlist;
use super::player::{self, Exit};
use crate::engine::library::database::{self, Group, Header, Order, Playlist, Track};
use crate::engine::library::scan;
use crate::engine::storage::settings::Origin;
use crate::resources::texts::Label;
use crate::resources::{Image, Pack, Text};
use crate::ui::components::list::{self, ListFrame, ListLayer, ListView, PageLabels, Panel, RowState};
use crate::ui::components::marquee::Scrolling;
use super::drive_select;
use crate::ui::components::{background, text};
use crate::ui::context::Context;
use crate::ui::navigator::{self, Event, Input, Nav, Screen};
use crate::ui::render::{render_all, Component, Dirty, Layers};
use crate::ui::theme::{self, VISIBLE_ROWS};
use minirust_sdk::display::{self, Rect};
use minirust_sdk::clock;
use minirust_sdk::keys::Key;

const ICON_LEFT: u16 = 0;
const LABEL_LEFT: u16 = 15;
const LABEL_LEFT_WIDTH: u16 = 103;
const ICON_RIGHT: u16 = 6;
const ICON_RIGHT_TOP: u16 = 5;
/// L'icône « aléatoire » de l'écran de lecture (16 × 14) à la place de la note (14 × 16).
pub const SHUFFLE_ICON_RIGHT: u16 = 5;
pub const SHUFFLE_ICON_TOP: u16 = 6;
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
const SHUFFLE: Text = Text(242);
/// Lignes avant les albums d'un artiste ou d'un genre : « Aléatoire », « Tout lire ».
const ALBUMS_FIRST: usize = 2;
/// Lignes avant les morceaux : « Aléatoire ».
const TRACKS_FIRST: usize = 1;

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
    /// « Aléatoire », puis une tranche d'un classement.
    Tracks(Order, usize, usize),
    Groups(Order),
    /// « Aléatoire », « Tout jouer », puis les albums d'un artiste ou d'un genre.
    Albums(Order, Group),
    /// Les listes `.m3u` relevées par la mise à jour.
    Playlists,
    Empty,
}

/// Une ligne : son texte, et son icône de dossier, de liste, de morceau ou d'aléatoire.
struct Line {
    label: Label,
    folder: bool,
    playlist: bool,
    shuffle: bool,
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
            // Vide sans morceau : « Aucune musique », pas une ligne « Aléatoire » seule.
            Rows::Tracks(_, _, 0) => 0,
            Rows::Tracks(_, _, count) => TRACKS_FIRST + *count,
            Rows::Groups(order) => header.groups(*order),
            Rows::Albums(order, group) => {
                let mut count = ALBUMS_FIRST;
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
        if index == 0 && matches!(self, Rows::Tracks(..) | Rows::Albums(..)) {
            return Line { label: ctx.text(SHUFFLE), shuffle: true, ..Line::EMPTY };
        }
        match self {
            Rows::Tracks(order, first, _) => {
                let track = database::track_at(*order, first + index - TRACKS_FIRST).and_then(Track::read);
                Line { label: track.map_or(Label::EMPTY, |t| t.name), ..Line::EMPTY }
            }
            Rows::Groups(order) => {
                let name = Group::read(*order, index).map_or(Label::EMPTY, |g| g.name);
                Line { label: if name.is_empty() { ctx.text(UNKNOWN) } else { name }, folder: true, ..Line::EMPTY }
            }
            Rows::Albums(order, group) => {
                if index == 1 {
                    return Line { label: Label::ascii(PLAY_ALL), folder: true, ..Line::EMPTY };
                }
                let mut name = Label::EMPTY;
                albums_in(*order, group, |at, _, album| {
                    if at + ALBUMS_FIRST == index {
                        name = *album;
                        return false;
                    }
                    true
                });
                Line { label: if name.is_empty() { ctx.text(UNKNOWN) } else { name }, folder: true, ..Line::EMPTY }
            }
            Rows::Playlists => Line { label: Playlist::read(index).map_or(Label::EMPTY, |p| p.name), playlist: true, ..Line::EMPTY },
            Rows::Empty => Line::EMPTY,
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

/// Lance la tranche au morceau `index`, ou dans le désordre (`None`).
fn start_tracks(ctx: &mut Context, order: Order, first: usize, count: usize, index: Option<usize>) {
    let tracks = (first..first + count).filter_map(|position| {
        let id = database::track_at(order, position)?;
        Track::read(id).map(|track| track.place)
    });
    let origin = Origin::Tracks { order: order as u8, first: first as u16, count: count as u16 };
    match index {
        Some(index) => ctx.player.play(&mut ctx.drives, &mut ctx.settings, tracks, origin, index),
        None => ctx.player.play_shuffled(&mut ctx.drives, &mut ctx.settings, tracks, origin),
    }
}

/// Remet en file ce qui jouait dans la médiathèque, à la reprise.
pub fn resume(ctx: &mut Context, origin: Origin, rank: usize) {
    if let Origin::Tracks { order, first, count } = origin {
        start_tracks(ctx, Order::from_number(order), first as usize, count as usize, Some(rank));
    }
}

/// Ouvre l'écran de lecture. Renvoie vrai s'il faut remonter jusqu'à l'accueil.
fn open_player(ctx: &mut Context) -> bool {
    ctx.player.is_active() && matches!(player::run(ctx), Exit::Home)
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

/// Une ligne du panneau droit et son icône, lue d'avance.
impl Line {
    const EMPTY: Line = Line { label: Label::EMPTY, folder: false, playlist: false, shuffle: false };

    fn icon(&self, selected: bool) -> Image {
        if self.shuffle {
            return Image::ShuffleIcon;
        }
        match (self.folder, self.playlist) {
            (true, _) => Image::ListFolder(selected),
            (_, true) => Image::ListPlaylist(selected),
            _ => Image::ListAudio(selected),
        }
    }
}

/// Le panneau droit : la page d'un niveau, la ligne choisie en surbrillance une fois entré.
struct RightRows {
    first: usize,
    lines: [Line; VISIBLE_ROWS],
    count: usize,
    cursor: Option<usize>,
}

impl RightRows {
    fn row_area(row: usize) -> Rect {
        ListView::new(Panel::Right, 0).row_area(row)
    }
}

impl Component for RightRows {
    fn area(&self) -> Rect {
        ListView::new(Panel::Right, 0).area()
    }

    fn draw(&self, pack: &mut Pack) {
        let clip = display::clip().unwrap_or(Rect::SCREEN);
        for (row, line) in self.lines.iter().enumerate() {
            let index = self.first + row;
            if index >= self.count || !Self::row_area(row).touches(clip) {
                continue;
            }
            let selected = self.cursor == Some(index);
            if selected {
                list::draw_empty(pack, Panel::Right, row, RowState::Selected);
            }
            let (icon_x, icon_top) = if line.shuffle { (SHUFFLE_ICON_RIGHT, SHUFFLE_ICON_TOP) } else { (ICON_RIGHT, ICON_RIGHT_TOP) };
            list::draw_image_at(pack, Panel::Right, row, icon_x, icon_top, line.icon(selected));
            list::append(Panel::Right, row, LABEL_RIGHT, line.label.as_slice(), theme::row_text(selected), LABEL_RIGHT_WIDTH);
        }
    }
}

/// Les rubriques, dans le panneau gauche.
struct SectionRows<'a>(&'a PageLabels);

impl list::Rows for SectionRows<'_> {
    fn count(&self) -> usize {
        SECTIONS.len()
    }

    fn draw(&self, pack: &mut Pack, panel: Panel, row: usize, index: usize, selected: bool) {
        list::draw_image(pack, panel, row, ICON_LEFT, SECTIONS[index].2);
        list::append(panel, row, LABEL_LEFT, self.0.get(index).as_slice(), theme::row_text(selected), LABEL_LEFT_WIDTH);
    }
}

/// Cadre de la médiathèque : fond, titre et rubriques. Les listes de lecture s'y posent.
struct LibraryFrame {
    frame: ListFrame,
    left: ListView,
    sections: PageLabels,
}

impl Layers for LibraryFrame {
    fn layers(&self, visit: &mut dyn FnMut(&dyn Component)) {
        self.frame.layers(visit);
        visit(&ListLayer { view: &self.left, rows: &SectionRows(&self.sections) });
    }
}

impl playlist::Frame for LibraryFrame {
    fn refresh(&mut self, _ctx: &Context) {}
}

/// Un niveau ouvert dans le panneau droit.
#[derive(Clone, Copy)]
struct Level {
    title: Text,
    rows: Rows,
    count: usize,
    cursor: usize,
}

/// Niveaux au plus : rubrique, artiste ou genre, album.
const MAX_LEVELS: usize = 3;

struct LibraryScreen {
    header: Header,
    frame: LibraryFrame,
    levels: [Option<Level>; MAX_LEVELS],
    depth: usize,
    right: RightRows,
    name: Option<Scrolling>,
    home: bool,
    /// Ouverte depuis l'onglet Lecture : quitter le dernier niveau ramène la médiathèque
    /// au début, comme l'origine.
    from_player: bool,
}

impl LibraryScreen {
    fn new(ctx: &mut Context) -> LibraryScreen {
        let mut sections = PageLabels::new();
        sections.load(0, SECTIONS.len(), |i| ctx.text(SECTIONS[i].1));
        LibraryScreen {
            header: Header::load(),
            frame: LibraryFrame { frame: ListFrame::new(Label::EMPTY), left: ListView::new(Panel::Left, 0), sections },
            levels: [None; MAX_LEVELS],
            depth: 0,
            right: RightRows { first: 0, lines: [Line::EMPTY; VISIBLE_ROWS], count: 0, cursor: None },
            name: None,
            home: false,
            from_player: false,
        }
    }

    fn level(&self) -> Option<Level> {
        self.depth.checked_sub(1).and_then(|top| self.levels[top])
    }

    /// Relit la page du panneau droit : le niveau ouvert, ou l'aperçu de la rubrique.
    fn load_right(&mut self, ctx: &mut Context) {
        let (rows, count, cursor) = match self.level() {
            Some(level) => (level.rows, level.count, Some(level.cursor)),
            None => {
                let rows = section_rows(SECTIONS[self.frame.left.cursor].0, &self.header);
                (rows, rows.len(&self.header), None)
            }
        };
        self.right.first = list::page_start(cursor.unwrap_or(0));
        for row in 0..VISIBLE_ROWS {
            let index = self.right.first + row;
            self.right.lines[row] = if index < count { rows.line(ctx, index) } else { Line::EMPTY };
        }
        self.right.count = count;
        self.right.cursor = cursor;
    }

    /// La ligne choisie repart du début ; elle défile d'un pas plus tard.
    fn restart_name(&mut self) {
        self.name = self.level().map(|level| {
            let row = level.cursor - list::page_start(level.cursor);
            let label = self.right.lines[row].label;
            Scrolling::new(list::text_zone(Panel::Right, row, LABEL_RIGHT, LABEL_RIGHT_WIDTH), label)
        });
    }

    /// Titre, panneaux : tout est à redessiner.
    fn show(&mut self, ctx: &mut Context, dirty: &mut Dirty) {
        let title = self.level().map_or(Text::LIBRARY, |level| level.title);
        self.frame.frame = ListFrame::new(ctx.text(title));
        self.load_right(ctx);
        dirty.add(Rect::SCREEN);
    }

    /// Ouvre un niveau, sauf s'il est vide : un message le dit alors sur l'écran assombri.
    fn push(&mut self, ctx: &mut Context, title: Text, rows: Rows, cursor: usize, dirty: &mut Dirty) {
        let count = rows.len(&self.header);
        if self.depth == MAX_LEVELS {
            return;
        }
        if count == 0 {
            // L'origine montre la rubrique, panneau droit vide, sous le message.
            let saved = self.right.cursor;
            let title_label = ctx.text(title);
            let previous = core::mem::replace(&mut self.frame.frame, ListFrame::new(title_label));
            self.right.cursor = None;
            ctx.message_over(NO_MUSIC, NO_MUSIC_MS, |ctx| render_all(&*self, &mut ctx.pack));
            self.frame.frame = previous;
            self.right.cursor = saved;
            dirty.add(Rect::SCREEN);
            return;
        }
        self.levels[self.depth] = Some(Level { title, rows, count, cursor: cursor.min(count - 1) });
        self.depth += 1;
        self.show(ctx, dirty);
    }

    fn pop(&mut self, ctx: &mut Context, dirty: &mut Dirty) {
        self.depth -= 1;
        self.levels[self.depth] = None;
        if self.depth == 0 && core::mem::take(&mut self.from_player) {
            self.frame.left.cursor = 0;
        }
        self.show(ctx, dirty);
    }

    fn play_tracks(&mut self, ctx: &mut Context, order: Order, first: usize, count: usize, index: Option<usize>) -> bool {
        start_tracks(ctx, order, first, count, index);
        ctx.report_unreadable(|ctx| render_all(&*self, &mut ctx.pack));
        open_player(ctx)
    }

    /// Lecture dans un niveau : jouer, ouvrir une liste, ou descendre d'un niveau.
    fn enter(&mut self, ctx: &mut Context, level: Level, dirty: &mut Dirty) -> Nav {
        let cursor = level.cursor;
        let home = match level.rows {
            Rows::Tracks(order, first, length) => self.play_tracks(ctx, order, first, length, cursor.checked_sub(TRACKS_FIRST)),
            Rows::Playlists => match Playlist::read(cursor) {
                Some(list) => playlist::run_over(ctx, list.place, &mut self.frame),
                None => false,
            },
            Rows::Groups(order @ Order::Album) => {
                if let Some(group) = Group::read(order, cursor) {
                    self.push(ctx, level.title, Rows::Tracks(order, group.first, group.count), 0, dirty);
                }
                return Nav::Stay;
            }
            Rows::Groups(order) => {
                if let Some(group) = Group::read(order, cursor) {
                    self.push(ctx, level.title, Rows::Albums(order, group), 0, dirty);
                }
                return Nav::Stay;
            }
            Rows::Albums(order, group) if cursor == 0 => self.play_tracks(ctx, order, group.first, group.count, None),
            Rows::Albums(order, group) if cursor == 1 => self.play_tracks(ctx, order, group.first, group.count, Some(0)),
            Rows::Albums(order, group) => {
                let (first, length) = Rows::album_range(order, &group, cursor - ALBUMS_FIRST);
                self.push(ctx, level.title, Rows::Tracks(order, first, length), 0, dirty);
                return Nav::Stay;
            }
            Rows::Empty => false,
        };
        if home {
            self.home = true;
            return Nav::Close;
        }
        self.show(ctx, dirty);
        Nav::Stay
    }

    /// Le niveau du haut de la médiathèque : les rubriques.
    fn sections_event(&mut self, ctx: &mut Context, key: Key, dirty: &mut Dirty) -> Nav {
        let cursor = self.frame.left.cursor;
        let count = SECTIONS.len();
        let next = match key {
            Key::Minus => (cursor + 1) % count,
            Key::Plus => (cursor + count - 1) % count,
            Key::Back => return Nav::Close,
            Key::Play => {
                let (section, title, _) = SECTIONS[cursor];
                match section {
                    Section::NowPlaying => {
                        if open_player(ctx) {
                            self.home = true;
                            return Nav::Close;
                        }
                    }
                    Section::Update => {
                        self.header = update(ctx);
                        self.frame.left.cursor = 0;
                    }
                    Section::Folders => drive_select::run(ctx),
                    _ => return self.push(ctx, title, section_rows(section, &self.header), 0, dirty).into_nav(),
                }
                self.show(ctx, dirty);
                return Nav::Stay;
            }
            _ => return Nav::Stay,
        };
        // Deux lignes à gauche, et l'aperçu de la rubrique à droite.
        let same_page = list::same_page(cursor, next);
        self.frame.left.move_to(next, dirty);
        if !same_page {
            let sections = &mut self.frame.sections;
            sections.load(next, count, |i| ctx.text(SECTIONS[i].1));
        }
        self.load_right(ctx);
        dirty.add(self.right.area());
        Nav::Stay
    }

    fn level_event(&mut self, ctx: &mut Context, mut level: Level, key: Key, dirty: &mut Dirty) -> Nav {
        let next = match key {
            Key::Minus => (level.cursor + 1) % level.count,
            Key::Plus => (level.cursor + level.count - 1) % level.count,
            Key::Back => {
                self.pop(ctx, dirty);
                return Nav::Stay;
            }
            Key::Play => return self.enter(ctx, level, dirty),
            _ => return Nav::Stay,
        };
        let previous = level.cursor;
        level.cursor = next;
        self.levels[self.depth - 1] = Some(level);
        if list::same_page(previous, next) {
            dirty.add(RightRows::row_area(previous % VISIBLE_ROWS));
            dirty.add(RightRows::row_area(next % VISIBLE_ROWS));
            self.right.cursor = Some(next);
        } else {
            self.load_right(ctx);
            dirty.add(self.right.area());
        }
        Nav::Stay
    }
}

/// `push` ne ferme jamais l'écran.
trait IntoNav {
    fn into_nav(self) -> Nav;
}

impl IntoNav for () {
    fn into_nav(self) -> Nav {
        Nav::Stay
    }
}

impl Layers for LibraryScreen {
    fn layers(&self, visit: &mut dyn FnMut(&dyn Component)) {
        self.frame.layers(visit);
        visit(&self.right);
        if let Some(name) = &self.name {
            visit(name);
        }
    }
}

impl Screen for LibraryScreen {
    fn input(&self) -> Input {
        Input::Keys
    }

    fn event(&mut self, ctx: &mut Context, event: Event, dirty: &mut Dirty) -> Nav {
        let Event::Key(key) = event else {
            if let Some(name) = &mut self.name {
                name.tick(dirty);
            }
            return Nav::Stay;
        };
        let nav = match self.level() {
            Some(level) => self.level_event(ctx, level, key, dirty),
            None => self.sections_event(ctx, key, dirty),
        };
        // Comme avant : chaque touche relance le nom choisi depuis le début.
        self.restart_name();
        nav
    }
}

fn open(ctx: &mut Context, screen: &mut LibraryScreen) {
    screen.restart_name();
    navigator::run(ctx, screen);
}

pub fn run(ctx: &mut Context) {
    let mut screen = LibraryScreen::new(ctx);
    screen.show(ctx, &mut Dirty::new());
    open(ctx, &mut screen);
}

/// Retour depuis l'écran de lecture ouvert par l'onglet Lecture : la liste d'où vient le
/// morceau, le curseur dessus, puis la médiathèque.
pub fn back_to_origin(ctx: &mut Context, origin: Origin) {
    // Le curseur sur le morceau, sous la ligne « Aléatoire ».
    let cursor = ctx.player.counter().0 as usize - 1 + TRACKS_FIRST;
    let Origin::Tracks { order, first, count } = origin else { return run(ctx) };
    let order = Order::from_number(order);
    let section = match order {
        Order::Name => Section::AllTracks,
        Order::Artist => Section::Artists,
        Order::Album => Section::Albums,
        Order::Genre => Section::Genres,
    };
    let left = SECTIONS.iter().position(|(item, _, _)| *item == section).unwrap_or(0);
    let mut screen = LibraryScreen::new(ctx);
    screen.frame.left.cursor = left;
    screen.from_player = true;
    let mut dirty = Dirty::new();
    screen.push(ctx, SECTIONS[left].1, Rows::Tracks(order, first as usize, count as usize), cursor, &mut dirty);
    if screen.depth == 0 {
        // Liste vide : la médiathèque, depuis le début.
        return run(ctx);
    }
    open(ctx, &mut screen);
}
