//! Composants visuels. Chacun sait se dessiner et rien d'autre : il ne lit pas les
//! touches et ne décide pas de ce qui s'affiche.
pub mod background;
pub mod cover_art;
pub mod dialog;
pub mod eq_sliders;
pub mod balance_gauge;
pub mod console;
pub mod format_line;
pub mod list;
pub mod lyrics_panel;
pub mod marquee;
pub mod option_list;
pub mod player_status;
pub mod progress_bar;
pub mod quality_badge;
pub mod reels;
pub mod status_bar;
#[cfg(feature = "etapes")]
pub mod step_line;
pub mod text;
pub mod time_label;
pub mod track_counter;
pub mod volume_gauge;
