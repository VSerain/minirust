#!/bin/bash
# Écrit une image sur un lecteur en mode MaskRom, avec le rkdeveloptool corrigé.
#
#   sudo tools/flash_maskrom.sh IMAGE.IMG
#
# Entrer en MaskRom : éteindre avec le trou RST, maintenir tous les boutons sauf marche,
# puis brancher le câble USB. L'écran reste noir.
#
# Pour revenir à l'original, relancer ce script avec le firmware d'origine du même modèle :
# MINIV400.IMG pour le 512 Mo, HIFIEC40.IMG pour le 8 Go.
set -e
RK="${RK:-/home/victor/tools/rkdeveloptool/rkdeveloptool}"
IMG="$1"
EXPECTED_BYTES=33554436

[ -f "$IMG" ] || { echo "Image introuvable : $IMG"; exit 1; }
[ -x "$RK" ] || { echo "rkdeveloptool introuvable : $RK"; exit 1; }
[ "$(stat -c %s "$IMG")" = "$EXPECTED_BYTES" ] || { echo "Taille inattendue, abandon."; exit 1; }
[ "$(dd if="$IMG" bs=1 skip=504 count=8 2>/dev/null)" = "RKnanoFW" ] || { echo "Ce n'est pas une image RKnano, abandon."; exit 1; }

echo -1 > /sys/module/usbcore/parameters/autosuspend 2>/dev/null || true
"$RK" ld
"$RK" td
echo
echo "Image : $IMG"
read -r -p "Écrire cette image sur le lecteur branché ? Tape OUI : " answer
[ "$answer" = "OUI" ] || { echo "Abandon, rien n'a été écrit."; exit 1; }
"$RK" wl 0 "$IMG"
"$RK" rd
echo "Terminé. Débranche, puis allume le lecteur."
