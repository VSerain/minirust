# minirust-firmware

Firmware libre de l'Echo Mini, écrit en Rust, construit sur `../sdk`.
Il ne contient aucun accès direct aux registres.

```sh
./firmware/build.sh
```

Dépose ensuite `firmware/HIFIRUST.IMG` dans l'émulateur, modèle 8 Go.

## Organisation

Trois couches, qui ne se mélangent pas :

| Couche | Rôle | Règle |
|---|---|---|
| `../sdk/` | parler au matériel | seul endroit avec des registres |
| `src/engine/` | lancer un morceau, balance, égaliseur, morceau suivant, réglages | aucun dessin |
| `src/ui/` | composants visuels et écrans | aucune logique audio ni disque |

```
src/
  main.rs              démarrage et enchaînement des écrans
  resources/           d'où viennent images, polices et textes
  engine/
    storage/           FAT32, fichiers, supports, dossiers, réglages
    codecs/            décodeurs : format d'un fichier, dialogue avec le cœur 1
    playback/          stream (lecture), sink, ring, output (DAC), playlist, WAV
    effects/           égaliseur
  ui/
    theme.rs           couleurs et dimensions
    context.rs         ce que les écrans partagent : images, réglages, touches
    components/        un fichier par élément visuel : il se dessine, c'est tout
    screens/           un fichier par écran ; les menus sont des tables
decoders/              décodeurs écrits en Rust (FLAC), testés sur PC, pas encore branchés
fonts/                 polices libres, au format du firmware (voir son README)
```

## Changer l'apparence

- Les images : `src/resources/drawings.rs`, une courte liste de formes par image (aplats,
  rectangles arrondis, icônes en points, texte). Les couleurs y sont aussi, et
  `src/ui/theme.rs` reprend celles que le code des écrans utilise.
- Les textes, français et anglais : `src/resources/texts.rs`.
- Les polices : `fonts/`, refaites par `../tools/make_fonts.py` (voir `fonts/README.md`).

Rien ne vient du firmware d'origine : MP3, FLAC et WAV sont lus par notre programme du
cœur 1 (`core1/`), et l'image produite peut être partagée.

**Pas encore sûr sur un vrai lecteur** : l'image a la taille, l'en-tête et le CRC d'une vraie
mise à jour, mais le code n'a jamais tourné sur du matériel. Commencer par `../diag/`, et
uniquement en MaskRom (voir le README à la racine).
