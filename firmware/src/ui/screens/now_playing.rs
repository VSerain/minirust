//! Onglet Lecture : montre le morceau en cours, reprend le dernier lancé, ou à défaut ouvre
//! la médiathèque. La reprise et le retour restent dans la liste d'où vient le morceau :
//! dossier, album ou liste de lecture.
use crate::engine::playback::player::Command;
use super::player::{self, Exit};
use super::{browser, library};
use crate::engine::library::m3u;
use crate::engine::storage::drives::Drive;
use crate::engine::storage::location::Location;
use crate::engine::storage::settings::{LastTrack, Origin};
use crate::ui::context::Context;

fn resume_folder(ctx: &mut Context, track: LastTrack) -> bool {
    let folder = ctx.load_folder(track.drive, track.folder);
    let Some(cursor) = folder.index_of(track.offset) else { return false };
    let location = Location::new(track.drive, track.folder);
    ctx.play_from_folder(&folder, location, cursor);
    true
}

fn resume_playlist(ctx: &mut Context, drive: Drive, origin: Origin, folder: u32, offset: u32, rank: usize) {
    ctx.player.clear_queue();
    if let Some(volume) = ctx.drives.volume(drive) {
        if let Some(entry) = volume.entry_at(folder, offset) {
            m3u::load(volume, drive, folder, &entry, |track| ctx.player.enqueue(track));
        }
    }
    ctx.player.play_queue(&mut ctx.drives, &mut ctx.settings, origin, rank);
}

/// Relance le dernier morceau, dans sa liste. Faux s'il n'existe plus.
fn resume(ctx: &mut Context) -> bool {
    let Some(track) = ctx.settings.last_track else { return false };
    let rank = track.rank as usize;
    match track.origin {
        Origin::Folder => {
            if !resume_folder(ctx, track) {
                return false;
            }
        }
        Origin::Playlist { folder, offset } => resume_playlist(ctx, track.drive, track.origin, folder, offset, rank),
        origin => library::resume(ctx, origin, rank),
    }
    // La liste a pu changer depuis : à défaut, on repart du dossier du morceau.
    let current = ctx.player.current();
    let same = ctx.player.is_active() && current.folder == track.folder && current.offset == track.offset;
    if !same && (!resume_folder(ctx, track) || !ctx.player.is_active()) {
        return false;
    }
    ctx.player.send(Command::Seek(track.position_ms));
    ctx.player.is_active()
}

pub fn run(ctx: &mut Context) {
    // Rien à reprendre : l'onglet mène à la médiathèque, comme sur le lecteur d'origine.
    if !ctx.player.is_active() && !resume(ctx) {
        return library::run(ctx);
    }
    if let Exit::List = player::run(ctx) {
        match ctx.player.origin() {
            Origin::Folder => {
                if let Some(location) = ctx.player.location() {
                    browser::run(ctx, location);
                }
            }
            Origin::Playlist { folder, .. } => {
                let drive = ctx.player.current().drive;
                browser::run(ctx, Location::new(drive, folder));
            }
            origin => library::back_to_origin(ctx, origin),
        }
    }
}
