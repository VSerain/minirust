# minirust @VERSION@

Firmware libre et **non officiel** pour le lecteur Snowsky Echo Mini, construit depuis le
commit `@COMMIT@` de <https://github.com/VSerain/minirust>. *English below.*

## ⚠️ À lire avant de flasher

- **Version expérimentale.** Essayée seulement sur un Echo Mini **512 Mo**. Le modèle **8 Go
  n'a jamais été essayé** sur un vrai lecteur.
- Flashe **uniquement par le mode MaskRom**, avec `tools/flash_maskrom.sh` du dépôt et un
  `rkdeveloptool` corrigé. **Ne dépose jamais cette image dans la mémoire du lecteur** : la
  mise à jour intégrée peut boucler sans fin.
- Essaie sur un lecteur que tu peux te permettre de récupérer. Pour revenir au firmware
  d'origine, flashe l'image officielle de ton modèle de la même façon.
- Aucune garantie : tu flashes à tes risques.

## Contenu

| Fichier | Pour |
|---|---|
| `MINIRUST.IMG` | Echo Mini 512 Mo |
| `HIFIRUST.IMG` | Echo Mini 8 Go (même contenu, nom attendu pour ce modèle ; jamais essayé) |
| `SHA256SUMS` | sommes de contrôle des images |
| `NOTICE.md`, `LICENSES/` | mentions et licences |

Formats lus : MP3, FLAC et WAV. Interface en français et en anglais, dessinée par le code
dans un style simple en attendant sa refonte. Aucun élément du firmware d'origine.

## Licences

Code sous MIT ou Apache-2.0 ; polices Fusion Pixel et GNU Unifont sous OFL 1.1 ; décodeur
MP3 Helix sous RealNetworks Public Source License (RPSL). Détail dans `NOTICE.md`.

Helix DNA Client technology included. Copyright (c) RealNetworks, Inc., 1995-2002. All
rights reserved. Le code source de Helix et de tout le firmware est disponible sous les
termes de la RPSL : <https://github.com/VSerain/minirust>, tag `v@VERSION@`.

---

# minirust @VERSION@ (English)

Free, **unofficial** firmware for the Snowsky Echo Mini player, built from commit
`@COMMIT@` of <https://github.com/VSerain/minirust>.

## ⚠️ Read before flashing

- **Experimental build.** Only tried on a **512 MB** Echo Mini. The **8 GB model has never
  been tried** on a real player.
- Flash **only through MaskRom mode**, with the repository's `tools/flash_maskrom.sh` and a
  patched `rkdeveloptool`. **Never drop this image into the player's storage**: the built-in
  updater can loop forever.
- Use a player you can afford to recover. To go back to stock, flash the official image for
  your model the same way.
- No warranty: you flash at your own risk.

## Contents

| File | For |
|---|---|
| `MINIRUST.IMG` | Echo Mini 512 MB |
| `HIFIRUST.IMG` | Echo Mini 8 GB (same content, name expected for that model; never tried) |
| `SHA256SUMS` | image checksums |
| `NOTICE.md`, `LICENSES/` | notices and licenses |

Plays MP3, FLAC and WAV. French and English interface, drawn by the code in a plain style
until it is redesigned. Nothing from the stock firmware.

## Licenses

Code under MIT or Apache-2.0; Fusion Pixel and GNU Unifont fonts under OFL 1.1; Helix MP3
decoder under the RealNetworks Public Source License (RPSL). Details in `NOTICE.md`.

Helix DNA Client technology included. Copyright (c) RealNetworks, Inc., 1995-2002. All
rights reserved. The source code of Helix and of the whole firmware is available under the
terms of the RPSL: <https://github.com/VSerain/minirust>, tag `v@VERSION@`.
