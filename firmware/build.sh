#!/bin/sh
# Compile le firmware et produit HIFIRUST.IMG, à déposer dans l'émulateur.
# Cette image n'est PAS flashable sur un vrai lecteur.
set -e
cd "$(dirname "$0")"
# Programme du cœur 1 (firmware/core1), rangé dans l'image avec les décodeurs.
(cd core1 && cargo build --release)
mkdir -p core1/out
arm-none-eabi-objcopy -O binary -j .text core1/target/thumbv7m-none-eabi/release/minirust-core1 core1/out/code.bin
arm-none-eabi-objcopy -O binary -j .data core1/target/thumbv7m-none-eabi/release/minirust-core1 core1/out/data.bin
export MINIRUST_CORE1=core1/out
cargo build --release
# Ce qui vient du firmware officiel est extrait une fois dans src/stock, puis on part de là.
if [ ! -d src/stock ] && [ -f ../HIFIEC40.IMG ]; then
    python3 ../tools/extract_stock.py ../HIFIEC40.IMG src/stock
fi
python3 ../tools/pack_firmware.py target/thumbv7m-none-eabi/release/minirust-firmware HIFIRUST.IMG src/stock
# Version de diagnostic pour un vrai lecteur qui se fige : etapes/MINIRUST.IMG.
cargo build --release --features etapes --target-dir target/etapes
mkdir -p etapes
python3 ../tools/pack_firmware.py target/etapes/thumbv7m-none-eabi/release/minirust-firmware etapes/HIFIRUST.IMG src/stock
