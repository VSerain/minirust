//! Choix du support, avant d'entrer dans l'explorateur.
use super::browser::{self, Flow};
use crate::resources::{Image, Text};
use crate::engine::storage::drives::Drive;
use crate::engine::storage::location::Location;
use crate::ui::components::list::{self, Panel, RowState};
use crate::ui::components::background;
use crate::ui::context::Context;
use crate::ui::theme::{self, MUTED};
use echo_sdk::keys::Key;

const DRIVE_ICON_OFFSET: u16 = 0;
const DRIVE_ICON_TOP: u16 = 1;
const DRIVE_NAME_OFFSET: u16 = 15;
const DRIVE_NAME_WIDTH: u16 = 103;

const DRIVES: [(Drive, Text); 2] = [(Drive::Internal, Text::DRIVE_FLASH), (Drive::Card, Text::DRIVE_CARD)];

/// Fond commun au choix du support et à l'explorateur.
pub fn draw_frame(ctx: &mut Context, title: Text, selected: Drive) {
    let title = ctx.text(title);
    background::draw(&mut ctx.pack, Image::ListBackground);
    ctx.draw_status(title.as_slice());
    let rows = if ctx.drives.card_inserted() { DRIVES.len() } else { 1 };
    for (row, (drive, name)) in DRIVES.iter().take(rows).enumerate() {
        let state = if *drive == selected { RowState::Selected } else { RowState::Normal };
        list::draw_empty(&mut ctx.pack, Panel::Left, row, state);
        list::draw_image_at(&mut ctx.pack, Panel::Left, row, DRIVE_ICON_OFFSET, DRIVE_ICON_TOP, Image::DriveIcon);
        list::append(Panel::Left, row, DRIVE_NAME_OFFSET, ctx.text(*name).as_slice(), theme::row_text(*drive == selected), DRIVE_NAME_WIDTH);
    }
}

pub fn drive_name(drive: Drive) -> Text {
    DRIVES.iter().find(|(d, _)| *d == drive).map_or(Text::DRIVE_FLASH, |(_, name)| *name)
}

pub fn run(ctx: &mut Context) {
    let mut index = 0;
    draw_frame(ctx, Text::BROWSE_FILES, DRIVES[index].0);
    loop {
        match ctx.wait_key() {
            Key::Minus | Key::Plus if ctx.drives.card_inserted() => index ^= 1,
            Key::Play => {
                let drive = DRIVES[index].0;
                match ctx.drives.volume(drive).map(|volume| volume.root()) {
                    Some(root) => {
                        if let Flow::Home = browser::run(ctx, Location::new(drive, root)) {
                            return;
                        }
                    }
                    None => {
                        let label = ctx.text(Text::NO_CARD);
                        list::draw_row(&mut ctx.pack, Panel::Right, 0, label.as_slice(), MUTED, RowState::Normal);
                        continue;
                    }
                }
            }
            Key::Back => return,
            _ => continue,
        }
        draw_frame(ctx, Text::BROWSE_FILES, DRIVES[index].0);
    }
}
