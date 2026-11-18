#!/bin/sh
# Compile le firmware et produit ECHORUST.IMG, à déposer dans l'émulateur.
# Cette image n'est PAS flashable sur un vrai lecteur.
set -e
cd "$(dirname "$0")"
cargo build --release
# Ce qui vient du firmware officiel est extrait une fois dans src/stock, puis on part de là.
if [ ! -d src/stock ] && [ -f ../HIFIEC40.IMG ]; then
    python3 ../tools/extract_stock.py ../HIFIEC40.IMG src/stock
fi
python3 ../tools/pack_firmware.py target/thumbv7m-none-eabi/release/echo-firmware ECHORUST.IMG src/stock
# Version de diagnostic pour un vrai lecteur qui se fige : etapes/MINIRUST.IMG.
cargo build --release --features etapes --target-dir target/etapes
mkdir -p etapes
python3 ../tools/pack_firmware.py target/etapes/thumbv7m-none-eabi/release/echo-firmware etapes/ECHORUST.IMG src/stock
