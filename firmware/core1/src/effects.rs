//! Traitements du son partagés avec le cœur 0 : les mêmes fichiers, compilés ici. Le cœur 1
//! n'en prend qu'une partie (les filtres arrivent calculés) : le reste est écarté au lien.
#![allow(dead_code)]
#[path = "../../src/engine/effects/equalizer.rs"]
pub mod equalizer;
#[path = "../../src/engine/effects/eq_tables.rs"]
pub mod eq_tables;
#[path = "../../src/engine/effects/custom_eq_tables.rs"]
pub mod custom_eq_tables;
