#!/bin/sh
# Compile le firmware de diagnostic : DIAGECHO.IMG (modèle 8 Go) et MINIDIAG.IMG (512 Mo).
# Les deux fichiers sont identiques ; le nom en MINI fait choisir le modèle 512 Mo à l'émulateur.
# Essai sur un vrai lecteur : uniquement avec tools/flash_maskrom.sh, voir README.md.
set -e
cd "$(dirname "$0")"
cargo build --release
python3 ../tools/pack_firmware.py target/thumbv7m-none-eabi/release/echo-diag DIAGECHO.IMG
cp DIAGECHO.IMG MINIDIAG.IMG
# Même diagnostic, qui clignote 1 à 8 fois entre les étapes de sa mise en route (src/marks.rs).
cargo build --release --features etapes --target-dir target/etapes
python3 ../tools/pack_firmware.py target/etapes/thumbv7m-none-eabi/release/echo-diag MINIETAPES.IMG
