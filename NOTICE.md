# Mentions / Notices

minirust est un firmware libre et non officiel pour le lecteur Snowsky Echo Mini. Il n'est ni
affilié à FiiO ou Snowsky, ni approuvé par eux. « Snowsky » et « Echo Mini » sont des marques
de leurs propriétaires, citées seulement pour désigner l'appareil.

minirust is free, unofficial firmware for the Snowsky Echo Mini player, neither affiliated
with nor endorsed by FiiO or Snowsky. "Snowsky" and "Echo Mini" are trademarks of their
respective owners, used only to identify the device.

Les images `.IMG` construites ne contiennent aucun élément du firmware d'origine. Elles
contiennent :

| Partie | Auteurs | Licence | Texte |
|---|---|---|---|
| Firmware, SDK, programme du cœur 1, dessins, textes | contributeurs de minirust | MIT ou Apache-2.0, au choix | `LICENSE-MIT`, `LICENSE-APACHE` |
| Décodeur MP3 Helix (`firmware/core1/helix/`) | RealNetworks, Inc. | RealNetworks Public Source License (RPSL) | `firmware/core1/helix/RPSL.txt` |
| Police de l'interface et petite police : Fusion Pixel Font | TakWolf et les auteurs des polices qu'elle assemble | SIL Open Font License 1.1 | `firmware/fonts/LICENSES/fusion-pixel/` |
| Police de secours : GNU Unifont | Roman Czyborra, Paul Hardy et al. | SIL Open Font License 1.1 | `firmware/fonts/LICENSES/unifont/LICENSE.txt` |

Les polices sont converties et recadrées (voir `firmware/fonts/README.md`) : ce sont des
versions modifiées au sens de l'OFL, qui ne portent pas les noms des polices d'origine.

## Helix

Helix DNA Client technology included. Copyright (c) RealNetworks, Inc., 1995-2002. All
rights reserved.

The source code of the Helix MP3 decoder used in this firmware (Covered Code) is available
under the terms of the RealNetworks Public Source License, in the `firmware/core1/helix/`
folder of <https://github.com/VSerain/minirust>, together with the source code of the whole
firmware. Each release is built from the tag of the same name.

Le code source du décodeur MP3 Helix, et celui de tout le firmware, est disponible sous les
termes de la RPSL à l'adresse ci-dessus. Chaque version publiée est construite depuis le tag
du même nom. Cette mention figure aussi dans le firmware : Réglages système, À propos, OK.
