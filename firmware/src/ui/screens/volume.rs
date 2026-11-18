//! Écran de volume, ouvert depuis l'écran de lecture. Il se referme tout seul.
use crate::engine::playback::output::apply_volume;
use crate::engine::storage::settings::{Choice, MAX_VOLUME};
use crate::resources::{Image, Text};
use crate::ui::components::{background, status_bar, text, volume_gauge};
use crate::ui::context::Context;
use crate::ui::gestures::Gesture;
use crate::ui::theme;
use echo_sdk::clock;
use echo_sdk::keys::Key;

const PLAYER_VOLUME: Text = Text(230);
/// Sans touche pendant ce temps, l'écran se referme.
const TIMEOUT_MS: u32 = 2000;
const TITLE_X: u16 = 60;
const TITLE_WIDTH: u16 = 200;
const TITLE_Y: u16 = 2;
const REEL_Y: u16 = 56;
const VOLUME_REEL_FRAMES: u8 = 5;
const LABEL_X: u16 = 110;
const LABEL_Y: u16 = 129;
const SPEAKER_WIDTH: u16 = 24;
const SPEAKER_HEIGHT: u16 = 20;

/// Les bobines tournent avec le volume : une image par niveau, relevé sur le firmware d'origine.
fn draw_reel(ctx: &mut Context, level: u8) {
    ctx.pack.draw(Image::VolumeReel(level % VOLUME_REEL_FRAMES), 0, REEL_Y);
}

/// Vrai si l'option « inverser les touches de volume » est active.
fn swapped(ctx: &Context) -> bool {
    ctx.settings.get(Choice::VolumeKeys) != 0
}

/// Dessine l'écran. Il sert aussi à la limite de volume : `shown` est alors la limite.
fn draw(ctx: &mut Context, title: Text, shown: u8) {
    let volume = ctx.settings.volume;
    let title = ctx.text(title);
    background::draw(&mut ctx.pack, Image::VolumeBackground);
    // Ce fond n'a pas le haut-parleur : on le reprend de celui des listes.
    ctx.pack.draw_part(Image::ListBackground, 0, 0, SPEAKER_WIDTH, SPEAKER_HEIGHT);
    status_bar::draw_edges(&mut ctx.pack, volume, ctx.player.is_active());
    text::draw_centered(TITLE_X, TITLE_WIDTH, TITLE_Y, title.as_slice(), theme::palette().accent);
    draw_reel(ctx, shown);
    // Le fond porte « + VOL − » : cette image le remplace quand les touches sont inversées.
    let swapped = swapped(ctx);
    if swapped {
        ctx.pack.draw(Image::VolumeLabel, LABEL_X, LABEL_Y);
    }
    volume_gauge::draw_ticks(&mut ctx.pack, None, shown, swapped);
    volume_gauge::draw_value(&mut ctx.pack, shown);
}

/// Monte ou baisse le volume d'un pas, sans rien dessiner ; rend le nouveau niveau.
fn step(ctx: &mut Context, plus_key: bool) -> u8 {
    // Le réglage « inverser les touches de volume » échange leur sens.
    let up = plus_key != swapped(ctx);
    let limit = ctx.settings.volume_limit();
    let volume = &mut ctx.settings.volume;
    *volume = if up { (*volume + 1).min(limit) } else { volume.saturating_sub(1) };
    apply_volume(&ctx.settings);
    ctx.settings.volume
}

/// Écran éteint : un pas de volume, sans ouvrir l'écran, comme le firmware d'origine.
pub fn step_blind(ctx: &mut Context, plus_key: bool) {
    step(ctx, plus_key);
    ctx.settings.save();
}

fn change(ctx: &mut Context, plus_key: bool) {
    let before = ctx.settings.volume;
    let volume = step(ctx, plus_key);
    let swapped = swapped(ctx);
    status_bar::draw_volume(&mut ctx.pack, volume);
    draw_reel(ctx, volume);
    volume_gauge::draw_ticks(&mut ctx.pack, Some(before), volume, swapped);
    volume_gauge::draw_value(&mut ctx.pack, volume);
}

/// Ouvre l'écran. `first_step` : touche à appliquer tout de suite, plus ou moins.
pub fn run(ctx: &mut Context, first_step: Option<bool>) {
    draw(ctx, PLAYER_VOLUME, ctx.settings.volume);
    if let Some(plus_key) = first_step {
        change(ctx, plus_key);
    }
    let mut last = clock::now_ms();
    loop {
        match ctx.gesture() {
            Some(Gesture::Down(Key::Plus) | Gesture::Repeat(Key::Plus)) => {
                change(ctx, true);
                last = clock::now_ms();
            }
            Some(Gesture::Down(Key::Minus) | Gesture::Repeat(Key::Minus)) => {
                change(ctx, false);
                last = clock::now_ms();
            }
            Some(Gesture::Click(Key::Play | Key::Menu | Key::Back)) => break,
            _ => {}
        }
        if clock::now_ms().wrapping_sub(last) >= TIMEOUT_MS {
            break;
        }
    }
    ctx.settings.save();
}

/// Réglage de la limite de volume. Lecture comme Retour gardent la valeur, et rien ne se
/// referme tout seul, comme sur le firmware d'origine.
pub fn run_limit(ctx: &mut Context, title: Text) {
    let mut limit = ctx.settings.volume_limit();
    draw(ctx, title, limit);
    loop {
        let before = limit;
        match ctx.key() {
            Some(Key::Plus) => limit = (limit + 1).min(MAX_VOLUME),
            Some(Key::Minus) => limit = limit.saturating_sub(1),
            Some(Key::Play | Key::Back) => break,
            _ => continue,
        }
        let swapped = swapped(ctx);
        draw_reel(ctx, limit);
        volume_gauge::draw_ticks(&mut ctx.pack, Some(before), limit, swapped);
        volume_gauge::draw_value(&mut ctx.pack, limit);
    }
    ctx.settings.set_volume_limit(limit);
    ctx.player.apply_volume(&ctx.settings);
    ctx.settings.save();
}
