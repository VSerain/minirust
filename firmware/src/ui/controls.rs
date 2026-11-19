//! Ce que font Plus, Moins et Lecture sur la musique : sur l'écran de lecture, et partout
//! quand l'écran est éteint (`Context::gesture`), pour régler le son dans la poche sans
//! rallumer, quel que soit l'écran affiché avant l'extinction.
use crate::engine::playback::player::Command;
use crate::engine::storage::settings::Choice;
use crate::ui::context::Context;

/// Avance ou recul à chaque répétition d'un appui long.
const SEEK_STEP_MS: i32 = 8000;

/// Ce que font les touches plus et moins. La touche plus vise le morceau précédent et le
/// retour en arrière, la touche moins le contraire.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Ouvre l'écran de volume sans rien changer.
    ShowVolume,
    /// Ouvre l'écran de volume et applique la touche.
    StepVolume,
    ChangeTrack,
    Seek,
}

/// Les trois façons d'appuyer, dans l'ordre des colonnes de `KEY_MODES`.
#[derive(Clone, Copy)]
pub enum Press {
    Click,
    Double,
    Long,
}

/// Modes de touches, dans l'ordre des options : clic, double clic et appui long.
const KEY_MODES: [[Action; 3]; 3] = [
    [Action::ShowVolume, Action::ChangeTrack, Action::Seek],
    [Action::ChangeTrack, Action::ShowVolume, Action::Seek],
    [Action::StepVolume, Action::StepVolume, Action::ChangeTrack],
];

/// Ce que fait `press` sur Plus ou Moins, selon le mode de touches réglé.
pub fn action(ctx: &Context, press: Press) -> Action {
    KEY_MODES[ctx.settings.get(Choice::KeyMode).min(KEY_MODES.len() - 1)][press as usize]
}

pub fn change_track(ctx: &mut Context, plus_key: bool) {
    ctx.player.send(if plus_key { Command::Previous } else { Command::Next });
}

/// Un pas d'avance ou de recul pendant un appui long, à partir de `seeking`. Au-delà de la
/// fin, on passe au morceau suivant et l'appui continue dessus.
pub fn seek_step(ctx: &mut Context, seeking: &mut Option<i32>, forward: bool) {
    let Some(stream) = ctx.player.stream() else { return };
    let duration = stream.duration_ms() as i32;
    let start = stream.position_ms() as i32;
    let at = seeking.unwrap_or(start) + if forward { SEEK_STEP_MS } else { -SEEK_STEP_MS };
    if at >= duration {
        *seeking = Some(0);
        ctx.player.send(Command::Next);
        ctx.player.send(Command::Hold(true));
        return;
    }
    *seeking = Some(at.max(0));
}

/// Fin de l'appui long : la lecture reprend à la position atteinte.
pub fn end_seek(ctx: &mut Context, seeking: &mut Option<i32>) {
    if let Some(position) = seeking.take() {
        ctx.player.send(Command::Seek(position as u32));
    }
    ctx.player.send(Command::Hold(false));
}
