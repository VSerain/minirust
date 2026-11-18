//! SDK matériel du Snowsky Echo Mini.
//!
//! Cette bibliothèque est la seule à toucher aux registres du SoC. Un firmware
//! l'importe et appelle des fonctions lisibles (`display::fill`, `keys::pressed`,
//! `audio::play`…) sans connaître les adresses matérielles.
//!
//! Organisation : un module par composant. `reg` est la brique de base, tous les
//! autres s'appuient dessus. Le détail des registres est dans
//! `docs/HARDWARE_API.md`.
//!
//! Attention : tout ceci a été validé dans l'émulateur, jamais sur un vrai
//! lecteur pour l'instant.
#![no_std]

pub mod adc;
pub mod audio;
pub mod backlight;
pub mod bluetooth;
pub mod board;
pub mod clock;
pub mod core1;
pub mod cpu;
pub mod cs43131;
pub mod display;
pub mod dma;
pub mod gpio;
pub mod i2c;
pub mod interrupts;
pub mod keys;
pub mod mailbox;
pub mod mmc;
pub mod power;
pub mod probe;
pub mod reg;
pub mod reload;
pub mod rtc;
pub mod startup;
pub mod uart;
pub mod usb;
pub mod watchdog;
