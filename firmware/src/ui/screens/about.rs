//! « À propos », une fois entré : licences, et la mention que la licence du décodeur MP3
//! Helix (RPSL, `core1/helix/`) demande dans le firmware même, avec l'adresse des sources.
//! N'importe quelle touche referme la page.
use crate::resources::drawings;
use crate::resources::texts::{self, Label};
use crate::ui::components::text;
use crate::ui::context::Context;
use crate::ui::theme;
use minirust_sdk::display;

const X: u16 = 10;
const FIRST_Y: u16 = 25;
const LINE_STEP: u16 = 15;

/// Lignes en français, puis en anglais : la mention de RealNetworks reste telle quelle.
const FRENCH: [&str; 9] = [
    "Logiciel libre non officiel, sans lien avec Snowsky",
    "Code : licence MIT ou Apache-2.0",
    "Polices : Fusion Pixel, GNU Unifont (OFL 1.1)",
    "Décodeur MP3 Helix, sous licence RPSL :",
    "Helix DNA Client technology included.",
    "Copyright (c) RealNetworks, Inc., 1995-2002.",
    "All rights reserved.",
    "Sources de tout le firmware, Helix compris :",
    "github.com/VSerain/minirust",
];
const ENGLISH: [&str; 9] = [
    "Unofficial free software, not affiliated with Snowsky",
    "Code: MIT or Apache-2.0 license",
    "Fonts: Fusion Pixel, GNU Unifont (OFL 1.1)",
    "Helix MP3 decoder, under the RPSL license:",
    "Helix DNA Client technology included.",
    "Copyright (c) RealNetworks, Inc., 1995-2002.",
    "All rights reserved.",
    "Source of the whole firmware, Helix included:",
    "github.com/VSerain/minirust",
];

pub fn run(ctx: &mut Context, title: Label) {
    ctx.absorb_keys();
    display::fill(0, 0, display::WIDTH, display::HEIGHT, drawings::BG);
    ctx.draw_status(title.as_slice());
    let lines = if ctx.settings.language == texts::LANGUAGE_FRENCH { &FRENCH } else { &ENGLISH };
    for (i, line) in lines.iter().enumerate() {
        let label = Label::from_str(line);
        let color = if i == 4 || i == 8 { theme::palette().accent } else { theme::palette().text };
        text::draw(X, FIRST_Y + i as u16 * LINE_STEP, label.as_slice(), color, display::WIDTH - X);
    }
    ctx.wait_key();
    ctx.absorb_keys();
}
