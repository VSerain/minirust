#!/bin/bash
# Sondes de démarrage pour le vrai lecteur (512 Mo) :
# - MINIBLINK.IMG : notre format d'image, rien que le clignotement de light.S ;
# - MINIPATCH.IMG : l'origine (../../MINIV400.IMG) dont les deux entrées clignotent.
# - MINITRANS.IMG : l'origine dont le module 0 est remplacé par le clignotement.
set -e
cd "$(dirname "$0")"
arm-none-eabi-as --defsym=DELAY=2000000 -o light.o light.S
arm-none-eabi-as -o blink.o blink.S
arm-none-eabi-ld -T ../link.x -o blink.elf blink.o light.o
python3 ../../tools/pack_firmware.py blink.elf MINIBLINK.IMG
python3 patch_stock.py ../../MINIV400.IMG MINIPATCH.IMG
python3 transplant.py ../../MINIV400.IMG MINITRANS.IMG
python3 transplant.py ../../MINIV400.IMG MINITWO.IMG --two-modules
python3 transplant.py ../../MINIV400.IMG MINIHEAD.IMG --two-modules --our-header
python3 transplant.py ../../MINIV400.IMG MINILEN.IMG --two-modules --our-length
python3 transplant.py ../../MINIV400.IMG MINICHAIN.IMG --two-modules --chain
python3 transplant.py ../../MINIV400.IMG MINIZA.IMG --two-modules --zero=B68:297CC
python3 transplant.py ../../MINIV400.IMG MINIZB.IMG --two-modules --zero=D68:297CC --zero=2988C:55744 --zero=55774:185BBC
