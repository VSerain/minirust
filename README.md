<p align="center"><img src="site/logo.svg" alt="logo minirust" width="128"></p>

# minirust

*Français · [English](README.en.md)*

Firmware libre et **non officiel** pour le baladeur **Snowsky Echo Mini**, écrit en Rust,
avec le SDK matériel sur lequel il est construit.

Le lecteur repose sur une puce Rockchip RKnano (deux cœurs Cortex-M3) et deux DAC CS43131.
Ce projet n'est ni affilié à FiiO/Snowsky ni approuvé par eux. « Snowsky » et « Echo Mini »
sont des marques de leurs propriétaires, citées seulement pour dire à quel appareil ce
firmware est destiné.

L'émulateur qui a servi à tout retrouver est dans un dépôt à part : **minirust-emu**.

> **État** : le firmware tourne sur un vrai lecteur 512 Mo (interface, son, touches,
> carte SD, USB). Le modèle 8 Go n'a pas encore été essayé. Lis « Essayer sur un vrai
> lecteur » avant tout flash : une erreur peut demander une récupération en mode MaskRom.

## Organisation

| Dossier | Contenu |
|---|---|
| `sdk/` | le SDK matériel : un module par composant (écran, boutons, DAC, stockage, USB, Bluetooth…). Seul endroit qui touche aux registres |
| `firmware/` | le firmware ; voir `firmware/README.md` |
| `firmware/core1/` | notre programme du second cœur : décodage MP3 (Helix) et FLAC, égaliseur |
| `firmware/decoders/` | décodeurs écrits en Rust (FLAC), sans dépendance au matériel |
| `diag/` | un firmware de diagnostic minimal ; voir `diag/README.md` |
| `tools/` | extraction du firmware d'origine, empaquetage, chargement par USB, flashage |
| `docs/HARDWARE_API.md` | la référence du matériel, pour écrire son propre firmware |
| `docs/ROADMAP_FIRMWARE.md` | ce qui est fait, ce qui reste, et les différences voulues avec l'origine |
| `docs/MOTEURS.md` | le son sur les deux cœurs : conception et mesures |

Les chemins `crates/…` et les outils de test (`tools/parcours.py`, `tools/perfdiff.py`,
`tools/hwdiff.py`…) cités dans `docs/` sont dans **minirust-emu**.

## Ce qu'il faut

- Rust avec la cible `thumbv7m-none-eabi` : `rustup target add thumbv7m-none-eabi`
- `arm-none-eabi-binutils` (`objcopy`, `size`) et Python 3
- **ta propre copie** de la mise à jour officielle (`HIFIEC40.IMG` pour le modèle 8 Go,
  `MINIV400.IMG` pour le 512 Mo), à télécharger chez Snowsky. Elle n'est pas dans ce dépôt
  et ne doit pas l'être.

## Construire

```sh
cp CHEMIN/VERS/HIFIEC40.IMG .   # une fois : ses images sont extraites
./firmware/build.sh
```

Produit `firmware/HIFIRUST.IMG` (8 Go) et `firmware/MINIRUST.IMG` (512 Mo), ainsi qu'une
version de diagnostic dans `firmware/etapes/` (console série par USB, mode debug).

Le firmware refait l'interface et le comportement de l'origine : explorateur, médiathèque
(artistes, albums, genres, listes `.m3u`, lecture aléatoire), écran de lecture avec
pochettes et paroles, égaliseurs dont un personnalisé, filtre, gain, balance, thèmes,
horloge, Bluetooth, stockage USB, reprise de lecture. MP3, FLAC et WAV sont décodés par
notre programme du second cœur ; les autres formats ne sont pas lus.

Quelques différences sont voulues : médiathèque commune à la mémoire interne et à la carte,
titres plutôt que noms de fichiers, listes `.m3u` dans la médiathèque. La liste complète est
dans `docs/ROADMAP_FIRMWARE.md`.

> **Fidèle à l'origine jusqu'au tag `parite-origine`.** Jusque-là, le firmware refait
> l'origine à l'identique ; après, il s'en éloigne volontairement. Pour un lecteur qui se
> comporte comme celui de Snowsky, construis ce tag : `git checkout parite-origine`.

### Ce qui vient du firmware d'origine

Les images sont encore extraites de **ta** copie du firmware officiel
(`tools/extract_stock.py`, dans `firmware/src/stock/`, ignoré par git). Les images `.IMG`
produites les contiennent donc : **garde-les pour ton usage, ne les redistribue pas**. Les
décodeurs, les polices et les textes ne viennent plus de l'origine : les polices sont libres
(`firmware/fonts/`, licence OFL), les textes, en français et en anglais, sont dans le code.

## Essayer sur un vrai lecteur

- Essaie sur un lecteur de rechange, pas sur celui de tous les jours.
- Passe **uniquement** par le mode MaskRom, avec `sudo tools/flash_maskrom.sh IMAGE.IMG`.
  Ne dépose jamais une image modifiée dans la mémoire du lecteur : la mise à jour intégrée
  peut boucler sans fin.
- Pour revenir à l'original, relance le même script avec l'image d'origine du même modèle.
- Avec la version de diagnostic flashée, `tools/usb_load.py` charge une nouvelle version en
  RAM par le câble, sans flasher : éteindre le lecteur ramène celle qui est flashée.

## Licence

Le code de ce dépôt est sous licence **MIT OR Apache-2.0**, au choix
(`LICENSE-MIT`, `LICENSE-APACHE`).

Exception : `firmware/core1/helix/` est le décodeur MP3 Helix de RealNetworks, sous ses
propres licences (RPSL, RCSL ; voir les fichiers de ce dossier).
