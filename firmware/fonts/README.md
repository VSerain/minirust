# Polices du firmware

Les deux polices de l'interface, au format que lit `src/resources/glyphs.rs`, produites par
`tools/make_fonts.py` à partir de polices libres. Elles remplacent celles du firmware
d'origine.

| Fichier | Taille | Sources, par ordre de priorité |
|---|---|---|
| `ui.bin.gz` | 16 lignes, ligne de base sous la 12e | Fusion Pixel Font 12 px proportionnelle, puis GNU Unifont 16 px |
| `small.bin.gz` | 12 lignes, ligne de base sous la 9e | Fusion Pixel Font 10 px proportionnelle, puis 8 px |

Un caractère qu'aucune source n'a reste vide. Le format est décrit en tête de
`tools/make_fonts.py` ; `tools/pack_firmware.py` le range dans l'image, décompressé.

## Sources

- **Fusion Pixel Font** 2026.11.10, variante `latin`, fichiers BDF :
  <https://github.com/TakWolf/fusion-pixel-font/releases/tag/2026.11.10>.
  © TakWolf et les auteurs des polices qu'elle assemble. SIL Open Font License 1.1 :
  `LICENSES/fusion-pixel/`.
- **GNU Unifont** 18.0.02, fichier `unifont-18.0.02.hex.gz` :
  <https://unifoundry.com/pub/unifont/unifont-18.0.02/font-builds/>.
  © Roman Czyborra, Paul Hardy et al. SIL Open Font License 1.1, ou GPL 2 ou ultérieure
  avec l'exception d'incorporation des polices : `LICENSES/unifont/LICENSE.txt`.

Ces polices sont converties et recadrées : ce sont des versions modifiées au sens de l'OFL,
qui ne portent pas les noms des polices d'origine.

## Refaire les fichiers

```sh
python3 tools/make_fonts.py \
    fusion-pixel-12px-proportional-latin.bdf \
    fusion-pixel-10px-proportional-latin.bdf \
    fusion-pixel-8px-proportional-latin.bdf \
    unifont-18.0.02.hex.gz firmware/fonts
```
