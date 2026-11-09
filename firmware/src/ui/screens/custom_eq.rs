//! Égaliseur personnalisé : cinq bandes, de 100 Hz à 10 kHz, réglables de -10 à +10 dB.
//!
//! Comme sur le firmware d'origine : Plus et Moins règlent la bande choisie, d'1 dB par
//! appui et en continu si on garde la touche ; Menu passe à la bande suivante et revient à
//! la première après la dernière. Lecture enregistre, Retour abandonne les changements.
//! Le son suit chaque pas, comme pour les préréglages.
use crate::engine::effects::custom_eq_tables::MAX_DB;
use crate::engine::effects::equalizer::CUSTOM;
use crate::engine::storage::settings::EQ_BANDS;
use crate::resources::Text;
use crate::ui::components::eq_sliders;
use crate::ui::context::Context;
use crate::ui::gestures::Gesture;
use echo_sdk::keys::Key;

/// Titre de l'écran : « Personnalisé ».
const TITLE: Text = Text(254);

fn draw(ctx: &mut Context, bands: &[i8; EQ_BANDS], selected: usize) {
    let title = ctx.text(TITLE);
    eq_sliders::draw(&mut ctx.pack, bands, selected);
    ctx.draw_status(title.as_slice());
}

/// Ouvre l'écran. Rend vrai si les réglages ont été enregistrés.
pub fn run(ctx: &mut Context) -> bool {
    let mut bands = ctx.settings.custom_eq;
    // Chaque ouverture repart de la première bande.
    let mut selected = 0;
    // Le OK qui a ouvert l'écran est encore enfoncé : son relâchement ne doit pas valider.
    ctx.absorb_keys();
    draw(ctx, &bands, selected);
    loop {
        let Some(gesture) = ctx.gesture() else { continue };
        let before = bands[selected];
        // Garder Plus ou Moins enfoncé répète le pas, à la cadence des gestes : l'origine
        // parcourt toute la glissière en moins de trois secondes.
        match gesture {
            Gesture::Down(Key::Plus) | Gesture::Repeat(Key::Plus) => bands[selected] = (before + 1).min(MAX_DB),
            Gesture::Down(Key::Minus) | Gesture::Repeat(Key::Minus) => bands[selected] = (before - 1).max(-MAX_DB),
            Gesture::Down(Key::Menu) => {
                selected = (selected + 1) % EQ_BANDS;
                draw(ctx, &bands, selected);
                continue;
            }
            // Un clic, pas un appui long : l'origine ignore OK gardé enfoncé.
            Gesture::Click(Key::Play) => {
                ctx.settings.custom_eq = bands;
                ctx.settings.save();
                return true;
            }
            // Le menu remet alors le réglage enregistré dans les oreilles. L'origine, elle,
            // garde l'aperçu jusqu'au morceau suivant, alors que l'écran l'a oublié.
            Gesture::Click(Key::Back) => return false,
            _ => continue,
        }
        if bands[selected] != before {
            draw(ctx, &bands, selected);
            ctx.player.preview_equalizer(CUSTOM, &bands, &ctx.settings);
        }
    }
}
