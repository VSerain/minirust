# Echo Mini — référence matériel & drivers

Document vivant, mis à jour au fil de l'émulateur, pour écrire ton propre
firmware. Chaque fait porte un niveau de confiance :

- **[V]** vérifié ici, sur le binaire `HIFIEC40.IMG` ou en exécution dans l'émulateur
- **[T]** vient de notes tierces (ReChord, EchoPod), pas encore re-vérifié ici
- **[?]** hypothèse

## 1. Vue d'ensemble

| Élément | Valeur | Source |
|---|---|---|
| SoC | Rockchip RKnano, 2× Cortex-M3 | [V] code Thumb-2, chaîne `RKnano SDK 1.0` ; [T] double cœur |
| Écran | 1,99" IPS 170×320, RGB565, contrôleur avec sa propre RAM | fiio.com ; [T] bus |
| DAC | 2× CS43131 (I2C0 + I2S1) | fiio.com ; [T] bus |
| Stockage | eMMC 8 Go ou 512 Mo + microSD (≤ 256 Go) | fiio.com, Read me |
| Batterie | Li-ion 1100 mAh | fiio.com |
| OS d'origine | RTOS | fiio.com |

## 2. Format de l'image `.IMG`  [V]

Taille `0x2000004` : 32 Mio + CRC sur 4 octets en fin de fichier.

En-tête externe :

| Offset | Contenu |
|---|---|
| `0x000` | version (`26 20 20 10` pour la V4.0), puis magic `0x76543210` à `+0x0C` |
| `0x010` | `Rockchip`, `0x030` `RKnano SDK 1.0` |
| `0x050` | sections, par groupes : un `u32` nombre d'entrées, puis autant de couples (offset, longueur) |
| `0x050` | firmware : 4 entrées, les trois premières vides (`0x200`, 0), la quatrième `0x200` et sa longueur à `0x070` |
| `0x070` | longueur du firmware : exactement la fin des modules (`0x1859BC` sur MINIV400) |
| `0x074` | 2 polices : petite police, police de l'interface |
| `0x0C8`, `0x0F4`, `0x148` | 1 entrée chacun : tables d'encodage, textes, images |
| `0x19C` | 1, entrée vide |
| `0x1F4` | fin du contenu arrondie à 4 Ko (`0x1FCC000`), où se trouve une **copie exacte des 512 premiers octets** |
| `0x1F8` | magic `RKnanoFW` |

**Démarrage sur le vrai lecteur** (17/11/2026) : le chargeur de la puce laisse le cœur sur
la PLL (`CRU 0x10` bit 0 à 1), des interruptions et SysTick actifs, et la BSS non effacée.
Le premier code de l'origine (`0x03056540`) coupe SysTick et toutes les interruptions, met sa
BSS à zéro et efface l'état d'exception (`sdk/src/startup.rs` fait de même) ; sa routine PLL
repasse le cœur sur le quartz avant d'éteindre la PLL (`board.rs`, `LeavePll`). Sans ce
retour, la puce se fige pendant la reprogrammation de la PLL.

**Indispensable sur le vrai lecteur** (essais sur un 512 Mo, `diag/blink`, 17/11/2026) : la
copie de l'en-tête à l'offset écrit en `0x1F4`. Sans elle, ou différente de l'en-tête, la puce
ne lance pas le firmware : écran noir, pas de rétroéclairage, pas d'USB. Le reste est toléré :
table réduite à 2 modules, contenu de l'origine effacé hors en-tête. La boot ROM entre bien
par la paire pile/entrée des données du module 0, comme le fait l'émulateur. Nos images
gardent la table des sections de MINIV400 telle quelle, seules valeurs vues démarrer.

Sections de HIFIEC40 (s'enchaînent exactement) :

| Offset | Taille | Contenu |
|---|---|---|
| `0x000200` | `0x18C440` | firmware (code, overlays) |
| `0x18C640` | `0x201C06` | petite police, 32 octets par caractère Unicode |
| `0x38E246` | `0x211C06` | police de l'interface, 33 octets : 16 lignes de 16 bits, puis largeur (bits 4:0) |
| `0x59FE4C` | `0x1CA34A` | tables d'encodage, 128 Ko par jeu de caractères |
| `0x76A196` | `0x2573A8` | textes : `u16` nombre de langues (21), puis un `u32` par langue ; enregistrements UTF-16 de `0x102` octets à partir de `+0x3A` |
| `0x9C153E` | `0x160A14C` | ressources images `ROCK26IMAGERES` (RGB565) |

### Table des modules  [V]

À `0x200` : `load_base = 0x03050000`, `count = 91`. À `0x208` : 91 enregistrements
de **32 octets** (8 × u32 LE). Attention : des notes tierces les décrivent comme
des lignes de 16 octets alternées, c'est inexact.

```c
struct Module {
    u32 code_load, code_exec, code_len;
    u32 data_load, data_exec, data_len;
    u32 bss_exec,  bss_len;
};
// offset_fichier(load) = 0x200 + (load - 0x03050000)
```

Le module 0 est le noyau résident, les 90 autres sont des overlays chargés à
la demande. Chaque `load` suit le précédent : `data_load = code_load + code_len`.

**La boot ROM lit les modules dans la flash**, elle ne range pas l'image en SRAM d'abord : les
données du module 0 de MINIV400 se chargent jusqu'à `0x030A5F6C` et son module 1 à
`0x030A6B30`, au-delà de la fin de la SRAM (`0x030A0000`). Notre code peut donc atteindre
`0x295CC` octets (il doit finir avant l'endroit où il est rangé, `0x030795CC`) : vérifié sur un
vrai 512 Mo le 19/11/2026 avec 0x28F00 octets de code (`PACK_PAD_CODE`), quand l'origine en a
0x27F78. Notre zone de code fait 164 Ko (`firmware/link.x`), pile et pochette au-dessus.

## 3. Démarrage  [V]

Il n'y a **pas de ROM API à reconstruire**. Des notes tierces décrivent une
« ROM API » à `0x02FE0000`, mais elle vient d'une analyse à la mauvaise adresse de
base : à `0x03050000`, aucun des 3357 `BL` du module 0 ne vise cette zone.

1. La boot ROM copie code et data des modules 0 **et 1** et met les BSS à zéro.
   Preuve pour le module 1 : `main` appelle `0x0307B72C` sans aucun chargeur avant.
   Il a des prologues sur 4 des 9 cibles, aucun autre module couvrant les 9 n'en a.
2. Elle lit `SP` et `PC` aux deux premiers mots de `data_exec` (`0x03004000`).
3. HIFIEC40 : `SP=0x03004000`, `PC=0x0305655D`.
4. Ce stub met le VTOR à `0x03050000`, recharge `SP`/`PC` depuis cette table et saute
   au vrai `main` (`0x03062E52`).

Mesuré sur un vrai 512 Mo par `diag/` (17/11/2026) : Cortex-M3 **r2p0** (`CPUID 0x412FC230`),
SRAM système 640 Ko, RAM du cœur 1 384 Ko (une fois son horloge ouverte), SysTick sans
horloge de référence utilisable (`STCALIB` annonce moins de 50 kHz, mesure de fréquence
impossible par ce moyen). Le tampon d'écriture du cœur doit être coupé (`ACTLR` bit 1) pour
que l'écran ne perde pas de pixels.

## 4. Carte mémoire

| Adresse | Rôle | Source |
|---|---|---|
| `0x00000000` | boot ROM (cœur 0) / alias RAM (cœur 1) | [T] |
| `0x01000000–0x0105FFFF` | RAM du cœur 1 | [T] |
| `0x03000000–0x0309FFFF` | SRAM système, **640 Ko** : au-delà, faute (mesuré sur un vrai 512 Mo par `diag/`) | [V] pile, data, code |
| `0x03050000` | code résident | [V] |
| `0x40000000+` | périphériques APB | [T] |
| `0x50010000` | GRF | [T] |
| `0x60000000+` | DMA, USB, SD/eMMC, LCD | [T] |
| `0xE000E000` | SCS Cortex-M3 (NVIC, SysTick) | [V] |

Blocs de 64 Ko hors RAM que l'origine utilise (relevé de l'émulateur, `known_block` dans
`crates/core/src/soc.rs`) : `0x0000`, `0x0106`, `0x0107`, `0x4003`–`0x4005`, `0x4009`,
`0x400B`–`0x400D`, `0x400F`, `0x4011`, `0x4012`, `0x4016`–`0x4018`, `0x5001`–`0x5003`,
`0x6000`–`0x6003`, `0x6005`, `0x6007`. Ailleurs, l'émulateur rend 0 et perd les écritures,
comme une mémoire absente (sur le vrai lecteur, l'accès peut aussi fauter). La commande
`unknown FICHIER` du mode `--repl` liste ces accès ; un parcours de lecture n'en trouve
aucun, ni pour l'origine ni pour ce firmware, sur les deux modèles.

L'origine occupe la SRAM système jusqu'à `0x0308D000` (environ 564 Ko) ; ce firmware jusqu'à
`0x0307F000` plus la pochette au-dessus : 148 Ko de code depuis `0x03050000`, puis la pile
(`0x03075000–0x0307F000`). Avant le 18/11/2026, le code avait 128 Ko et la pile commençait à
`0x03070000`. La pile garde au moins 8 Ko de marge pendant la lecture.

### Secteur réservé au firmware Rust

`0x41000` : réglages de `firmware/`, signature `ERST`, puis volume et balance. Ce secteur
n'appartient pas au firmware d'origine ; l'émulateur le conserve avec les réglages.

## 5. Variantes matérielles  [V]

Le 8 Go et le 512 Mo ne diffèrent pas que par la taille : le stockage parle un
autre protocole, sur le même contrôleur DW-MMC (`0x60030000`).

| | 8 Go | 512 Mo |
|---|---|---|
| Firmware | `HIFIECxx.IMG` | `MINIVxx.IMG` |
| Puce | eMMC (`CMD1`, EXT_CSD) | SD NAND (`CMD8 0x1AA`, `ACMD41`) |
| Cluster formaté | 4 Ko | 512 o |

Mesuré sur le vrai 512 Mo (17/11/2026) : la SD NAND est une **SDSC** (ACMD41 sans le bit
CCS), donc **adressée en octets** : l'argument de `CMD17`/`CMD24` est le secteur × 512 (l'origine
le fait). Après l'identification, l'origine passe en **4 bits** (`ACMD6` argument 2, `CTYPE = 1`),
horloge `CRU 0x30 = 0x9F000100` et `CLKDIV = 0` : environ 4,3 Mo/s en lecture, mesurés par
notre console de démarrage (1 bit et diviseur 4 rendaient l'interface très lente).

Disposition du stockage interne. Elle dépend de la taille de la zone système, lue dans l'IDB
(`+0x202`, en Mo) : 128 Mo dans l'émulateur, **68 Mo sur le vrai 512 Mo**. L'origine en déduit
`SAVE = 0x2000 + taille × 0x800` et `MBR = SAVE + 0x64000` (vérifié dans l'émulateur en faisant
varier la taille) ; sur le vrai 512 Mo, MBR en `0x88000`, volume FAT32 de 207 Mo. Le tableau
suivant vaut pour 128 Mo :

| LBA | Contenu |
|---|---|
| `0x40` + n×`0x400` (n = 0..4) | IDB : magic `0xFCDC8C3B`, `NANO` à `+0x20A` [T] |
| `0x2000` | slot firmware 1, puis slot 2 |
| `0x42000` | bloc `SAVE`, 16 secteurs : `"SAVE"` + version firmware + réglages (langue à `+0x10`) |
| `0x42010–0x96407` | index de la médiathèque : il désigne les fichiers par position, il devient faux si le volume change |
| `0x9A000` | (`SAVE + 0x58000`) données de notre firmware : réglages, puis médiathèque, `0x2000` secteurs (`layout.rs`) |
| `0xA6000` | MBR, une partition à +`0x40` (type `0x0B` ; `0x0C` sur le vrai 512 Mo) |
| `0xA6040` | FAT32 `ECHO MINI`, LBA relatifs au MBR, `hidden = 0` |

Dans `SAVE` : `+0x10` langue, `+0x2E` compteurs de la médiathèque (u16, titres d'abord),
`+0x40` position de reprise (`FF FF` par défaut), `+0x42` drapeau géré par le firmware : le modifier peut provoquer un **formatage** du volume utilisateur [V], son sens exact reste à établir [?]. Compteurs et index doivent rester cohérents
avec le volume : sinon le firmware affiche « format non pris en charge » sur tous les titres.

Le firmware ne finalise la médiathèque qu'à l'**extinction propre** : il réécrit alors `SAVE`
puis met `GPIO2.6` à 0 pour couper son alimentation. Une coupure brutale après une mise à jour
laisse un état incohérent (titres inconnus, « format non pris en charge », voire un plantage).

**Piège** : si `SAVE` est absent au démarrage, le firmware reformate le volume utilisateur.

## 6. Interruptions  [V]

Table vivante en RAM à `0x03004000` (VTOR final).

| IRQ | Périphérique | Note |
|---|---|---|
| exc 15 | SysTick | recharge `0xEA5FF` = tick de 10 ms à 96 MHz |
| 4 | SD (microSD) | ISR `0x0305F141`, paramètre port 0 |
| 3 | eMMC / stockage interne | ISR `0x0305F145`, paramètre port 1 |
| 6 | DMAC | |
| 20 | SARADC, fin de conversion | l'ISR range le résultat par canal |
| 8 | inconnu | ISR `0x03062343` |
| 9–12 | Mailbox canaux 0–3 | sur les deux cœurs |
| 24 | UART | [?] |
| 36 | inconnu | ISR `0x03050F41` |

Cœur 1 : IRQ 1 synthèse MPEG, 7 IMDCT, 9–12 mailbox, 40 DMA 2.

## 7. Périphériques

| Bloc | Base | Source |
|---|---|---|
| GPIO0 / GPIO1 / GPIO2 | `0x40160000` / `0x40170000` / `0x50030000` | [V] |
| UART (DW 16550) | `0x400C0000` | [V] LCR à `+0x0C`, SRR `+0x88` |
| SARADC | `0x400D0000` | [V] |
| PWM rétroéclairage | `0x400F0000` | [T] |
| MAILBOX | `0x40110000` | [T] |
| Chien de garde (DW WDT) | `0x40120000` | [V] voir plus bas |
| CRU | `0x40180000` | [V] PLL |
| GRF | `0x50010000` | [V] |
| DMAC (DW_ahb_dmac) | `0x60000000` | [V] |
| SD / stockage interne (DW-MMC) | `0x60020000` / `0x60030000` | [V] |
| VOP (écran) | `0x60070000` | [V] |

### GPIO  [V]

`+0x00` DATA, `+0x04` DIRECTION, `+0x50` niveau d'entrée.

| Pin | Rôle |
|---|---|
| GPIO2.5 | Power, actif haut |
| GPIO2.6 | maintien de l'alimentation : à 0, l'appareil s'éteint (sur batterie ; câble USB branché, il reste alimenté) |
| GPIO0.11 | détection SD, **actif bas** |
| GPIO2.4 | PWM rétroéclairage [T] |
| GPIO0.13 / GPIO2.8 | prise 3,5 mm / 4,4 mm [T] |

### SARADC et touches  [V]

Résultat `+0x00` (10 bits), statut `+0x04` (bit 0 occupé), contrôle `+0x08` :
bits 2:0 canal, bit 3 alimentation, bit 4 START, bit 5 activation IRQ, bit 6 fin de conversion.

Canal 0, batterie : `mV = (val × 2) × 2500 / 1024`. Sous 3400 mV hors USB, le firmware s'éteint.

Contrôle (`+0x08`) : canal bits 2:0, alimentation bit 3, départ bit 4, interruption bit 5,
fin de conversion bit 6. **Le bit 6 ne monte que si le bit 5 est mis** (vrai lecteur,
18/11/2026) : sans lui, une attente du bit 6 finit toujours par expiration (~20 ms par
lecture, la boucle des écrans perdait les deux tiers de son temps sur les boutons). Le bit 5
seul ne déclenche rien tant que l'interruption 20 reste coupée dans le NVIC. L'origine, elle,
enchaîne ses conversions dans cette interruption (`0x03060DA2`).

Canal 1, échelle de résistances (seuils lus dans le firmware, `0x03062854`) :

| Lecture | Touche | Code interne |
|---|---|---|
| 0–69 | Volume + | `0x8` |
| 70–183 | Volume − | `0x4` |
| 200–319 | Lecture / OK | `0x40` |
| 320–409 | Menu | `0x2` |
| 450–549 | Retour | `0x1000` |
| > 1000 | aucune | `0` |

À l'appui et au relâchement, la tension traverse un instant les plages des autres touches :
une lecture isolée tombée à ce moment donne une touche fantôme (constaté sur le vrai lecteur).
Ne retenir un changement que s'il est lu deux fois de suite (nous : 5 ms d'écart).

Démarrage : Power doit rester appuyé ~1,2 s (600 tours de 2 ms, `0x03062DB6`).
Maintenu trop longtemps, c'est un appui long : écran « SEE YOU », extinction.
Power + Retour au démarrage déclenche un mode spécial [?].

### Écran : VOP + panneau ST7789  [V]

Le panneau a sa propre RAM, il n'y a pas de framebuffer côté SoC.

| Registre | Offset | Rôle |
|---|---|---|
| `VOP_MCU_CON` | `+0x00` | bits 2:1 ≠ 0 : données 16 bits, sinon 8 bits |
| `VOP_MCU_TIMING` | `+0x08` | `0x1041` |
| `VOP_MCU_CMD` | `+0x28` | octet de commande |
| `VOP_MCU_DATA` | `+0x2C` | paramètre, ou un pixel RGB565 entier en mode 16 bits |

`VOP_MCU_TIMING` compte en cycles d'horloge : l'origine le change avec l'horloge du cœur,
pendant que celui-ci tourne sur le quartz (`0x1041` à 96 MHz, `0x2062` pour son réglage
intermédiaire `0x2000`, `0x3083` à 232 MHz). Gardé à `0x1041` à 232 MHz, la dalle perd des
octets, paramètres de commande compris : image en double, teinte bleue jusqu'au redémarrage.
Le VOP ne fait pas non plus attendre le cœur : avec le tampon d'écriture du cœur actif
(`ACTLR.DISDEFWBUF` à 0), des pixels se perdaient déjà à 96 MHz.
Le VOP garde aussi des pixels en attente : une commande envoyée juste après une image
copiée d'une traite peut se perdre. Sur le vrai lecteur à 232 MHz, la fenêtre de la pochette
(125 px) n'était pas prise et l'image partait dans celle de l'image d'avant (136 px) : en
biais, bleutée, alors que l'image en mémoire était juste (18/11/2026). Espacer les pixels n'y
changeait rien. On attend 4 µs avant la première commande qui suit des pixels [?] ; l'origine
appelle une fonction par pixel et va moins vite. L'émulateur ne reproduit rien de tout ça.

Séquence d'init relevée :

```
11                     sleep out
36 60                  MADCTL : paysage
3A 05                  RGB565
A4 44 44
B2 0C 0C 00 33 33      porch
B7 35 / BB 1A / C0 2C / C2 01 / C3 0B / C4 20 / C6 0F
D0 A4 A1 / D6 A1
E0 F0 06 0B 07 07 24 2E 32 46 37 13 13 2D 33
E1 F0 02 06 09 08 05 29 44 42 38 14 14 2A 30
21                     inversion
29                     display on
```

Dessin : `2A 0000 013F` (colonnes 0–319), `2B 0023 00CC` (lignes **35–204**), `2C`, puis les pixels.
La zone visible commence à la ligne 35 de la RAM du panneau.

### DMAC  [V]

DesignWare AHB DMA standard, 8 canaux, pas de `0x58`.
`SAR +0x00`, `DAR +0x08`, `LLP +0x10`, `CTL +0x18/+0x1C`, `CFG +0x40/+0x44`.
Global : `RawTfr 0x2C0`, `MaskTfr 0x310`, `ClearTfr 0x338`, `ChEnReg 0x3A0`
(les masques ont un write-enable dans l'octet haut).

Son vers l'I2S, réglages de l'origine, **exigés par le vrai lecteur** (17/11/2026 : sans
eux, aucun son et une lecture figée à 00:00) : canal 5, `DAR = 0x40030024`,
`CTL_LO = 0x00909125` (INT_EN, 32 bits, destination fixe, rafales de 8, mémoire vers
périphérique, destination sur le maître AHB 1), `CFG_LO = 0x840` (handshake matériel côté
destination), `CFG_HI = 0x1007` (handshake n° 2 = émission I2S1). Le canal 0 de l'origine
copie en parallèle les échantillons décodés de la RAM du cœur 1 (handshake logiciel,
`CFG_LO = 0xC00`). L'émulateur part des valeurs de reset (`CFG_LO = 0xE00`), bloque un
transfert vers l'I2S sans le handshake n° 2, et ne lève l'interruption qu'avec INT_EN.

### DW-MMC  [V]

Porte d'horloge du contrôleur de la carte microSD (`0x60020000`) : `0x40180084` bit 8
(écriture masquée, 0 = ouverte, `0x01000000`). Au démarrage, l'origine l'ouvre, initialise
le contrôleur, puis la referme s'il n'y a pas de carte (`0x01000100`). Une séquence de
démarrage relevée sans carte laisse donc la carte muette sur le vrai lecteur ; l'émulateur
ignore les portes d'horloge et ne le montre pas.

Fin d'une écriture : `RINTSTS` bit 3 (DTO) ne monte qu'une fois la carte sortie de l'état
occupé, donc après la programmation de la mémoire (plusieurs ms sur la SD NAND du 512 Mo,
250 ms permis par la norme SD). Une attente comptée en lectures de registre (2 millions)
expirait à 232 MHz sur le vrai lecteur : toutes les écritures de la médiathèque échouaient.
Il faut une attente en temps (500 ms). L'émulateur termine l'écriture tout de suite.

Lecture : un CMD17 par secteur coûte ~1,3 ms par secteur sur le vrai lecteur. L'origine lit
plusieurs secteurs par CMD18 (`BYTCNT` = n × 512) puis CMD12 (`0x414C`, bit 14 « stop
abort »), comme `Host::read_blocks`. Après l'arrêt, des mots du secteur suivant peuvent rester
dans la FIFO : vider la FIFO (`CTRL` bit 1) avant chaque lecture, sinon la lecture suivante
rend ces mots en premier (pochette brouillée sur le vrai lecteur, invisible dans l'émulateur)
[?, à confirmer].

Contrôleur Synopsys standard. Points propres à ce firmware :

- transferts par interruption, 16 mots par `RXDR`/`TXDR` ;
- le driver **préremplit la FIFO avant** d'envoyer une commande d'écriture ;
- `INTMASK = 0x283C`, `FIFOTH = 0x300F0010`.

### CRU  [V]

`+0x00/+0x04/+0x08` configuration PLL. Le bit 10 de `+0x04` indique le verrouillage.
Tick système 96 MHz après init.

`+0x30` : horloges du stockage, écriture à masque. Bits 0 à 4 : diviseur − 1 de la carte
microSD, bit 7 : sa source (0 = PLL, 1 = quartz 24 MHz) ; bits 8 à 12 et 15 : la même chose
pour la mémoire interne (routine de l'origine `0x0305F832`). Sur la PLL, l'horloge **suit la
vitesse du cœur** : la PLL sort 1392 MHz à 232 MHz, mais seulement 96 MHz à 96 MHz. Il faut donc
recaler ce registre à chaque changement de vitesse (`clock::set_core_clock` le fait, avec le
diviseur d'I2C0). Valeurs : carte microSD `0x1F` à 232 MHz (≈ 43,5 MHz, puis `CLKDIV = 4`),
`0x01` à 96 MHz (48 MHz) ; SD NAND `0x1B` / `0x01` ; identification d'une carte sur le quartz,
`0x009F009F`. Laissée à `0x1F` à 96 MHz, la carte tournait vers 375 kHz : son haché et lecteur
figé sur le vrai 512 Mo.

`+0x80` à `+0x9C` : portes d'horloge ; `+0xC0` à `+0xCC` : resets. Écriture à masque
(16 bits du haut : bits visés ; 16 bits du bas : valeur), un bit à 1 coupe l'horloge ou tient
le bloc en reset. Le démarrage de l'origine (et `board.rs`) coupe presque tout ; chaque pilote
rouvre ensuite ce qu'il utilise. **L'émulateur ignore horloges et resets** : un oubli ne s'y
voit pas, d'où les contrôles plus bas. Bits relevés, rôle déduit du moment où l'origine les ouvre :

| Bit | Ouvert par l'origine | Pilote du SDK |
|---|---|---|
| `0x80` b10, diviseur `0x2C = 0x17` | à 6 ms, avant les touches : SARADC [T] | `board.rs` |
| `0xC0` b13 (reset) | à 0,82 s, avant l'écran ; rôle inconnu | `board.rs` |
| `0xA4` b0, `0xC4` b7 (reset) | à 1,53 s, avec le rétroéclairage : PWM [T] | `backlight.rs` |
| `0xA0` b3, `0xC4` b10 | I2C0, ouvert et refermé à chaque échange | `i2c.rs` |
| `0xA0` b4, `0xC4` b11 | I2C1 (horloge temps réel) | `i2c.rs` |
| `0xA0` b15, `0xC4` b15 | à 3,83 s, juste avant d'activer le chien de garde | jamais |
| `0x80` b14, `0x84` b0/2/3, `0xA0` b2, `0xA4` b6, `0xC0` b4 | au lancement d'un morceau : I2S et son DMA [T] | `audio.rs` |
| `0x8C` b0–8, `0x90` b0–3/8–10/12, `0x80` b2, `0x9C`, `0xA4` b2, `0xC0` b14/15, `0xC4` b14, `0xC8` b0–2, `0xCC` b6 | avant de copier le programme du cœur 1 : sa RAM, le cœur, ses accélérateurs [T] | `core1.rs` |
| `0xCC` b2 | reset du cœur 1 | `core1.rs` |

### GRF : fonction des broches  [T]

Écriture à masque, 2 bits par broche (0 = GPIO, 1 = fonction principale). Déduit des accès
de l'origine : `+0x00` GPIO0.0–7, `+0x04` GPIO0.8–15, `+0x08` GPIO0.16–23, `+0x0C`
GPIO0.24–31, `+0x20` GPIO1.0–7, `+0x40` GPIO2.0–7, `+0x44` GPIO2.8–15.

| Broches | Fonction 1 | Réglée par |
|---|---|---|
| GPIO0.15–25 | bus de l'écran | `display.rs`, comme l'origine à 0,978 s |
| GPIO2.4 | PWM du rétroéclairage | `backlight.rs` |
| GPIO2.10/11, 2.12/13 | I2C0, I2C1 | `i2c.rs` ; l'origine les rend au GPIO entre deux échanges |

Avant 0,978 s, l'origine lit l'identifiant de la dalle en pilotant ces broches à la main
(GPIO0.16–23 en entrée, GPIO0.12 comme strobe, 5 coups) ; ce firmware saute cette lecture.

Contrôles de l'émulateur : la commande `warnings` du mode `--repl` liste les périphériques
utilisés sans leur broche ou leur horloge (écran, rétroéclairage, I2S, SARADC, RAM du cœur 1),
`check_hardware` dans `crates/core/src/soc.rs`. L'origine et ce firmware n'en déclenchent
aucun. `tools/hwdiff.py` compare deux traces `mmlog` (horloges, resets, état des registres).

### Double cœur  [V]

Le cœur 1 (décodage) est tenu en reset par `CRU+0xCC` : `0x00040004` l'y met,
`0x00040000` le libère. Il voit la RAM `0x01000000` aussi à l'adresse 0, et démarre
sur le vecteur à `0x01000000`.

Le firmware copie le décodeur voulu depuis les modules, code à `0x01000000`, données à `0x01020000` :

| Module | Codec | | Module | Codec |
|---|---|---|---|---|
| 73 | MP3 (libmad) | | 78 | FLAC |
| 74 | WMA | | 79 | ALAC |
| 75 | AAC | | 80 | APE |
| 76 | WAV | | 81 | DFF |
| 77 | OGG | | 82 | DSF |

### Mailbox  [V]

Base `0x40110000`, 4 canaux par sens. **Écrire la commande puis la donnée : c'est la
donnée qui lève l'interruption** (IRQ 9+n sur le cœur destinataire).

| Offset | Registre |
|---|---|
| `+0x00` / `+0x04` | A→B : activation IRQ / statut (écrire 1 pour effacer) |
| `+0x08+8n` / `+0x0C+8n` | A→B : commande / donnée |
| `+0x28` / `+0x2C` | B→A : activation / statut |
| `+0x30+8n` / `+0x34+8n` | B→A : commande / donnée |

**Un message ne laisse de trace que sur un canal activé par son destinataire** (vrai lecteur,
17/11/2026) : le cœur 1 ouvre `+0x00` en démarrant, le cœur 0 doit ouvrir `+0x28` (bits 0, 3,
1 puis 2, comme l'origine) **avant** de relâcher le cœur 1, qui annonce « prêt » aussitôt.
Sans cela, le cœur 1 tourne mais son « prêt » se perd, et la lecture ne démarre jamais.
L'émulateur applique désormais cette règle.

Protocole observé :

| Canal | Sens | Commande | Rôle |
|---|---|---|---|
| 0 | B→A | 1 | cœur 1 prêt |
| 0 | A→B / B→A | 2 / 3 / 4 | pause du cœur 1 : demande, accusé, reprise |
| 1 | A→B | 1 | ouvrir le décodeur |
| 1 | B→A | 2 / 3 | échec / succès (donnée = pointeur d'infos) |
| 1 | A→B / B→A | 4 / 5 | décoder une trame / trame prête |
| 2 | A→B / B→A | 101 / 102 | infos fichier / accusé |
| 2 | B→A / A→B | 105 / 106 | seek |
| 2 | B→A / A→B | 107 / 108 | lecture (`{buf, len, handle}`) / octets lus |

### Piloter un décodeur d'origine  [V]

Vérifié en faisant jouer les modules par `firmware/` : la sortie est identique à ffmpeg
pour FLAC et ALAC, et 46 à 72 dB pour les formats avec pertes.

Avant de libérer le cœur 1 : mettre sa RAM à zéro, copier code et données, puis écrire la
table des fréquences au début des données. Le décodeur s'en sert pour ses attentes : à
zéro il bloque, car son compteur repart de `0xFFFFFFFF`.

| Mot | Valeur |
|---|---|
| 0, 2, 4–7, 12–14 | 144 000 000 |
| 8–10 | 48 000 000 |
| 11 | 72 000 000 |
| 27 | 1 000 000 |
| 33 | 24 000 000 |

Fiche `101`, en mots : `[1]` taille du fichier, `[5]` et `[9]` numéro du décodeur (MP3 0,
WMA 1, AAC 2, WAV 3, OGG 4, FLAC 6, ALAC 7 ; APE, DFF et DSF supposés 8 à 10 [?]). Pour le
MP4, `[0]` vaut `0x00020100` et `[10]` vaut 7 (AAC) ou 13 (ALAC).

- `107` `{tampon, taille, curseur}` : lit à la position du curseur. En fin de lecture, **le
  cœur 0 remplace `taille` par la nouvelle position**, puis répond `108` avec les octets lus.
- `105` `{décalage, origine, curseur}` : origine 0 début, 1 courant, 2 fin ; réponse `106`.
  Il y a un curseur par table MP4, jusqu'à trois.
- `3` / `5` : fiche avec, en octets, `+0` position ms, `+4` durée ms, `+8` débit, `+C` bits,
  `+10` Hz, `+14` voies, `+1C` pointeur du son, `+20` trames. Son entrelacé gauche puis
  droite : 2 octets par échantillon en 16 bits, 3 en 24 bits.
- `6` : fin de fichier. AAC et ALAC ne l'envoient pas : comparer position et durée.
- `11` / `12`, `13` / `14` : arrêt et fermeture. Inutiles si on remet le cœur 1 en reset.

Deux pièges de synchronisation, car **un canal n'a qu'un emplacement et le décodeur
n'attend jamais qu'il se libère** :

- entre `102` et `OPEN`, attendre que le décodeur ne lise plus. Pour OGG et ALAC, répondre
  0 octet à ces lectures, sans changer de position ;
- ne pas envoyer `DECODE` pendant une lecture anticipée : ses demandes suivantes
  écraseraient celle en cours.

### Réglages audio mesurés  [V]

Écrits au lancement d'un morceau, et aussi à la validation dans le menu, en pleine lecture. Déplacer le curseur ne les change pas. L'égaliseur, lui, s'entend dès le déplacement du curseur : le volume est coupé (0xFF) puis rétabli autour du changement, et Retour rétablit la valeur enregistrée. La balance est écrite à chaque pas.

| Réglage | Registre | Valeurs |
|---|---|---|
| Filtre | `0x090000` | `02` rapide phase min., `42` rapide linéaire, `82` lent min., `C2` lent linéaire, `22` sans suréchantillonnage |
| Gain | `0x080000` | `10` faible, `31` élevé |

L'égaliseur est logiciel et n'agit que sur le son 16 bits : le 24 bits passe intact. Chaque
préréglage baisse aussi le niveau général pour éviter la saturation (`Basses` : −7 dB).
Le firmware d'origine coupe environ 200 ms au début et perd la dernière trame incomplète.

**Égaliseur personnalisé**  [V] mesuré au bruit blanc, bande par bande, à ±10, +5 et en mélange :
cinq filtres en cloche du *Audio EQ Cookbook*, Q = 1/√2, centrés vers 100, 314, 1000, 3148 et
10 000 Hz (étiquetés 100, 300, 1K, 3K, 10K), gain de la bande en dB, pas de 1 dB, de −10 à
+10. Les bandes s'enchaînent et la sortie est toujours multipliée par 3/8 (−8,52 dB), même à
plat. Écart du modèle : 0,15 dB rms, le bruit de la mesure. Tables : `tools/custom_eq.py`.

Dans l'image, `0xC5CCC`…`0xCBE74` contient 50 blocs de 25 filtres en cloche Q20, de −12 à
+12 dB, un mot par coefficient dans l'ordre `−a1, −a2, b0, b1, b2`, au tiers d'octave
(80 à 640 Hz à 44,1 kHz) [V]. Son usage n'est pas établi : ni les bandes 1K à 10K ni les
préréglages n'y figurent [?].

### Accélérateurs audio du cœur 1  [V]

DMA 2 (`0x01070000`) : mêmes registres que le DMAC, IRQ 40 sur le cœur 1.

**LPC FLAC** `0x01060000` : `+0x0C` job (`0xA0000000 | len << 15 | 3` démarre),
`+0x2C` `ordre << 16 | décalage << 8`, coefficients à `+0xB000` (le plus ancien d'abord),
entrée à `+0x40`, sortie à `+0xA0`, statut `+0x08` bit 15.

**IMDCT MP3** `0x60010000` : écrire 18 mots à `+0x00` (le dernier démarre le calcul),
IRQ 7, lire 36 mots à `+0x48`, acquitter par `0` à `+0x80C`.
Sortie 12 bits plus bas que l'entrée, car la fenêtre suivante est en Q12.
Formule : `z[i] = Σ X[k]·cos(π/72·(2i+19)(2k+1))`. Les blocs courts passent par un chemin logiciel (`0x57D8`) [?].

**Synthèse MPEG** `0x60050000` : `+0x804` canal en bit 0, écrire 32 échantillons
sous-bande (28 bits fractionnaires) à `+0x00`, IRQ 1, relire 32 PCM 16 bits au même endroit,
acquitter à `+0x810`. C'est le banc polyphase ISO 11172-3 complet, avec une mémoire V par canal.

### Sortie audio  [V]

I2S1 `0x40030000` : `TXCR +0x00`, `CKR +0x08`, `DMACR +0x10`, `XFER +0x1C`, `CLR +0x20`,
`TXDR +0x24`. En mode 32 bits (`TXCR = 0x401F`), un mot par voie, échantillon calé à gauche.

Le PLL audio est dans l'ACODEC (`0x40090200`) :

```
fs = PLL / (CRU+0x20 diviseur + 1) / (MDIV + 1) / (TSD + 1)
44,1 kHz : 56448 kHz / 5 / 4 / 64      48 kHz : 61440 kHz / 5 / 4 / 64
```

| `+0x08` | `+0x0C` | `+0x10` bits 7:4 | PLL (kHz) |
|---|---|---|---|
| `0x12` | `0x19` | 3 | 28224 |
| `0x24` ou `0x49` | `0x19` | 3 | 56448 |
| `0x18` | `0x19` | `0xA` | 30720 |
| `0x30` | `0x19` | `0xA` | 61440 |
| `0x30` | `0x19` | 9 | 122880 |
| `0x30` / `0x60` | `0x32` | 8 | 20480 / 40960 |
| `0x60` | `0x19` | 8 | 81920 |

Mise en route (`0x03051B40`) : `+0x00` bit 2 à 0, `+0x14` bit 2 à 1, `+0x00 = 0x10`,
paramètres dans `+0x04`, `+0x08`, `+0x0C`, `+0x10` bits 7:4, `+0x14` bits 0 et 2 à 0, puis
**5 ms d'attente** avant `+0x00` bit 2 à 1 (sortie de l'horloge). Sans cette attente, sur le
vrai lecteur, le premier morceau après l'allumage grésillait d'un bout à l'autre (la PLL part
de l'arrêt, les DAC sont réglés juste après) ; les suivants étaient propres.

Pièges de timing, valables pour ton firmware comme pour un émulateur : les pilotes d'origine
mettent à jour leurs compteurs **après** avoir lancé un job, et le FLAC teste un drapeau puis
fait `WFI`. Ils supposent que les accélérateurs prennent du temps.

Fréquence CPU observée : 96 MHz au repos, 144 MHz en lecture, 232 MHz en MP3 320 kbps.

Pièges DMA : en mode liste chaînée, le canal charge d'abord l'élément pointé par `LLP` et
ignore ses registres de bloc.

### I2C et DAC CS43131  [V]

I2C0 `0x40040000` (IRQ 31), I2C1 `0x40050000` (IRQ 30), contrôleur Rockchip :
`CON +0x00` (bit 0 activation, 3 START, 4 STOP), `MRXADDR +0x08`, `MTXCNT +0x10`, `MRXCNT +0x14`,
`IEN +0x18`, `IPD +0x1C` (2 fin TX, 3 fin RX, 4 START, 5 STOP, 6 NAK), `TXDATA +0x100`, `RXDATA +0x200`.
Le pilote dort jusqu'à l'interruption de chaque étape.

Deux puces sur I2C0, adresses `0x60` et `0x66` (une par voie). Écriture :
`[adresse][MAP 23:16][15:8][7:0][contrôle][données]`.

| MAP | Rôle |
|---|---|
| `0x010000–2` | identifiant `43 13 10` |
| `0x090000` | filtre numérique |
| `0x090001` / `0x090002` | volume PCM B / A : 0,5 dB d'atténuation par pas [T], `0xFF` muet |
| `0x080000` | gain casque |

Mesuré : niveau 30 = `0x5F`, niveau 15 = `0x6E`, soit un pas de registre par niveau.

Mise en route, relevée sur l'origine au premier morceau (port GPIO2, `0x50030000`) [V] :

| Étape | GPIO2.0 | GPIO2.1 | GPIO2.2 | Délai ensuite |
|---|---|---|---|---|
| départ | 1 | 1 | 0 | 0 |
| activation | 1 | 1 | 1 | 1,4 ms |
| impulsion de reset | 1 | 0 | 1 | 0,6 ms |
| | 1 | 1 | 1 | 5,4 ms |
| | 1 | 0 | 1 | 0,6 ms, puis la table d'init en I2C |
| démarrage du flux, avant le volume | 0 | 0 | 1 | — |

GPIO2.0 retombe donc pendant la lecture : ce n'est pas l'alimentation des puces, son rôle
reste inconnu. Au démarrage du lecteur, sans aucun accès I2C, l'origine met aussi GPIO2.0 et
GPIO2.1 à 1 (vers 3,7 s) puis GPIO2.0 à 0 (vers 5,2 s) ; ce firmware ne le reproduit pas.
Après la table d'init, l'origine écrit le volume `0x5C` puis la valeur voulue.
GPIO1.4 (passée en GPIO par `0x50010020 = 0x03000000`) est mise à 0 avec l'alimentation des
DAC, puis à 1 54 ms après leur table d'init, avant le son : sans doute l'ampli casque ou une
sourdine [?]. Le SDK fait de même (`cs43131.rs`).
Dans la table d'init, l'origine attend 54 ms après chaque écriture de `0x0B0000` et 7,3 ms
après `0x020000 = 0xA6` (ampli casque), et règle les DAC **avant** de lancer la PLL audio et
l'I2S. Sans ces pauses, sur le vrai lecteur, le premier morceau après l'allumage grésillait.
Suite de l'origine au premier morceau (MINIV400), après la table : PLL audio et I2S lancés,
~67 ms d'horloge à vide, puis arrêt de l'I2S (`XFER = 0`, reset CRU `0xC0`), le port série
(`0x05000A/B`), la fréquence (`0x01000B`) et un volume d'attente `0x69` ; GPIO2.14 (haute
depuis le démarrage) passe à 0, l'I2S reste arrêtée ~58 ms puis repart, GPIO2.0 retombe et
GPIO2.14 remonte, avant le volume voulu. Sans l'arrêt-relance, le premier morceau
grésillait encore parfois ; le suivant, qui relance l'horloge, était propre. GPIO2.14 ressemble à une
sourdine de sortie [?]. Lancer le son avant l'horloge donnait un claquement et un premier
morceau parfois abîmé sur le vrai lecteur (correction en cours d'essai).
La balance passe par un volume différent sur chaque puce. Essai sur le vrai lecteur
(2026-11-18 : balance vers L en atténuant `0x60`, le son était plus fort à droite) : la puce `0x60` sort l'oreille **gauche**, `0x66` la droite. L'égaliseur, lui, est appliqué au PCM par le logiciel.

Non émulé pour l'instant : prises jack, contrôleur USB. La présence du câble est le bit 1 de `0x500100E8` (GRF) : seul, il déclenche la charge, le menu USB de l'origine attend en plus une énumération par un PC.

### Contrôleur USB  [T]

Synopsys DWC2 (OTG) en mode device à `0x60080000` : registres globaux (`+0x04` GOTGINT,
`+0x08` GAHBCFG, `+0x10` GRSTCTL, `+0x14` GINTSTS, `+0x18` GINTMSK), device (`+0x800` DCFG,
`+0x804` DCTL, `+0x810`–`+0x81C` masques), point 0 (`+0x900` DIEPCTL0, `+0xB00` DOEPCTL0),
`+0xE00` PCGCCTL. Chaînes de debug de l'origine : `USB:Detect Start`, `USB:SPEED_HIGH`…

Câble branché, l'origine (relevé de l'émulateur, 18/11/2026) ouvre l'horloge et libère les
resets, puis règle le PHY dans le GRF, avant de toucher au contrôleur :

```
40180080 = 00800000          CRU : porte d'horloge (bit 7 ouvert)
401800C0 = 00020000, 00040000, 00010000   resets relâchés (bits 1, 2, 0)
500100B8 = 00010000
500100B4 = 000E0002, puis 00010000
50010098 = 00040004
50010088 = 0C000C00
50010084 = E01F0003
5001008C = 001C0014
50010080 = 00070004
```

Détail des fonctions de l'origine (`0x030689D4`) : porte `0x80` bit 7 puis `0x98` bit 10
ouvertes (5 µs après chacune), resets bits 1, 2, 0 relâchés (5 ms après chacun), 5 ms, PHY
(`B8`, `B4`, `98`, `B4`), 200 ms, puis les quatre réglages `88`, `84`, `8C`, `80`, puis le cœur.

Interruption **5** (bit 21 des registres NVIC, comptés en exceptions). Contrôleur utilisé
sans DMA (`GAHBCFG = 0x81`) : tout passe par les FIFO, statut de réception lu par `GRXSTSP`.
Les FIFO gardent leur taille par défaut. Les bits de `DAINT` (donc `GINTSTS.IEPINT/OEPINT`)
ne montent que pour les causes non masquées dans `DIEPMSK`/`DOEPMSK` : un pilote sans masques
doit lire `DOEPINTn` lui-même, ou traiter le SETUP au retrait de son statut (genre 4).

**Détection d'un PC** : l'origine attend d'abord un *suspend* (`GINTSTS` bit 11, le bus reste
au repos quelques ms après le branchement) puis un *reset* (bit 12). Alors seulement (« Detect
Ok »), elle relance le contrôleur avec sa vraie pile : stockage de masse (classe 08/06/50),
VID `071B` PID `3203`, « ECHO MINI », points 1 IN et 1 OUT en bulk 512 octets, et l'écran
« USB connecté ». Une charge seule ne produit ni l'un ni l'autre.

L'émulateur modélise ce contrôleur (`crates/core/src/usb.rs`) avec un PC simulé qui énumère
le périphérique : la pile de l'origine va au bout sans changement. REPL : `usb 1`,
`usbhost FICHIER` (ce que voit le PC), `usblog FICHIER` (accès aux registres, avec le PC de
l'instruction), `serial FICHIER` (ce que le port série USB a reçu).

Le firmware Rust, version `etapes`, s'en sert comme port série (CDC ACM, `sdk/src/usb.rs`,
VID `1209` PID `0001` de test pid.codes) : les lignes du journal y partent en entier,
précédées du temps en ms. Essayé sur le vrai lecteur le 18/11/2026 : reconnu du premier coup
(`/dev/ttyACM0`), journal reçu sans perte. Point important : le point bulk IN doit utiliser
la FIFO d'émission 0 (partagée, `TxFNum` = 0, comme l'origine) ; avec la FIFO 1, une ligne
passait, puis 4 octets de déchets, puis plus rien. Dans l'autre sens, des commandes texte
(`firmware/src/ui/console.rs`) : touches simulées, état, lecture et écriture de mots.

**Configuration matérielle** (lue sur le vrai lecteur, 23/11/2026) : `GHWCFG2 = 0x0820CC42` (esclave
seulement, sans DMA ; 3 points en plus du point 0), `GHWCFG3 = 0x01340480` (compteur d'octets de
`DIEPTSIZ`/`DOEPTSIZ` sur **11 bits** : 2047 octets au plus par commande, paquets sur 4 bits),
`GHWCFG4 = 0x09E04061` (FIFO d'émission **partagée** ; **3 points IN, point 0 compris**). File des
requêtes d'émission : 2 paquets d'avance (`GNPTXSTS` bits 23:16). Conséquences vérifiées :
- port série (données IN + notifications IN) et stockage de masse (IN) ne tiennent pas ensemble :
  essayé avec le stockage sur le point 3, le PC n'en recevait aucune réponse et réinitialisait le
  lecteur. Le firmware présente l'un **ou** l'autre (`usb::Mode`), le stockage sur le point 1 comme
  l'origine ;
- une commande IN de 4096 octets ne part pas : les envois sont coupés à 3 paquets (1536 octets) ;
- câble retiré, le contrôleur doit être remis en route entièrement au branchement suivant (sinon
  le PC ne lit plus le descripteur, erreur -110) ;
- après un reset du bus, un point OUT pouvait rester « actif » sans plus rien recevoir : le pilote
  suit lui-même l'armement de ses points.

**Stockage de masse** (`sdk/src/usb/storage.rs`, écran « USB connecté ») : Bulk-Only, SCSI (INQUIRY,
TEST UNIT READY, REQUEST SENSE, READ/WRITE(10), capacités, MODE SENSE, START STOP pour l'éjection),
deux supports (LUN 0 mémoire interne à partir du MBR utilisateur, la zone système restant hors
d'atteinte ; LUN 1 carte SD). Vu par Linux sur le vrai lecteur : deux disques amovibles, montés
seuls. Le cœur passe à 232 MHz pendant la session : à 96 MHz, remplir la FIFO (un mot par µs)
bridait tout à 2 Mo/s. Mesuré ensuite en lecture : 4,8 Mo/s (mémoire interne), 2,3 Mo/s (carte).
L'anneau du son (128 Ko, libre musique arrêtée) sert de tampon : une commande à la carte par
requête du PC (CMD18, CMD25 en écriture).

**Charger un firmware sans flasher** (`tools/usb_load.py`, commande `charger`) : le code et
les données arrivent dans la RAM du cœur 1 (arrêté, `core1::hold`), vérifiés par CRC-32,
puis un bout de code indépendant de sa place, recopié à `0x0309F000`, les met à
`0x03050000` et `0x03004000`, reprend pile et point d'entrée dans les deux premiers mots des
données, et y saute (`sdk/src/reload.rs`). Le nouveau firmware repart par `take_over` comme
au démarrage ; le port série disparaît puis revient. Essayé sur le vrai lecteur le
18/11/2026 : 148 Ko en 0,1 s, redémarrage, lecture et cœur 1 normaux ensuite. Rien n'est
écrit en flash : éteindre et rallumer ramène le firmware flashé. Les ressources (images,
polices, textes) restent celles de la flash.

### I2C1 : horloge temps réel  [V]

Une puce de type PCF8563 / BM8563 à l'adresse `0x51` (`0xA2` en 8 bits). Vers 3,8 s,
l'origine lit 9 octets à partir du registre `0x02` (`MRXADDR = 0x010000A3`,
`MRXRADDR = 0x01000002`, `CON = 0x23` : envoi du registre puis lecture, NAK au dernier
octet), puis écrit `0x00` dans le registre `0x00` (horloge en marche).

| Registre | Contenu (BCD) |
|---|---|
| `0x02` | secondes ; bit 7 : heure perdue |
| `0x03` / `0x04` | minutes / heures (24 h) |
| `0x05` / `0x06` | jour / jour de la semaine, 0 = dimanche |
| `0x07` | mois ; bit 7 : siècle suivant |
| `0x08` | année dans le siècle |

Vérifié en simulant la puce : l'origine affiche alors la date et l'heure qu'elle contient,
jour de la semaine compris.

Mise en route, relevée sur l'origine : GRF `0x500100BC = 0x200C0008`, broches
`0x50010044 = 0x0C000C00` puis `0x03000300`, horloge `0x401800A0 = 0x00100000`, reset
`0x401800C4 = 0x08000800` puis `0x08000000`, diviseur `0x001D001D` (l'origine prend aussi
`0x000E000E` selon la fréquence). Voir `sdk/src/rtc.rs`.

L'émulateur la simule (`crates/core/src/rtc.rs`) : la page web la met à l'heure locale de
l'ordinateur, la ligne de commande au 1er janvier 2026 à 12 h, ou à `--rtc 2026-11-11T15:42:00` ;
la commande `rtc` du mode `--repl` donne son heure en secondes depuis 2000.

### Chien de garde  [V]

DesignWare WDT à `0x40120000` : `CR +0x00`, `TORR +0x04`, `CRR +0x0C` (écrire `0x76`
relance). L'origine ouvre son horloge (`CRU 0xA0` bit 15) et sort son reset (`0xC4` bit 15)
à 3,83 s, l'active à 5,1 s (`TORR = 0x0D`, `CR = 0x17`), et le relance toutes les 60 ms dès
1,5 s, sans effet tant qu'il est coupé. Le démarrage (`board.rs`, comme l'origine) le coupe
et le tient en reset dès 4 ms : même armé par le chargeur, il ne peut pas redémarrer le
lecteur. Le SDK ne l'active jamais ; il le relance à chaque tic (`sdk/src/watchdog.rs`), sans
effet. L'émulateur ne le simule pas.

### Processeur : identité, fréquence, fautes  [?]

Registres standard du Cortex-M3, lus par `sdk/src/cpu.rs` et `sdk/src/probe.rs`. Sur le vrai
lecteur, les valeurs restent à relever avec le firmware de diagnostic (`diag/`).

| Registre | Adresse | Usage |
|---|---|---|
| `CPUID` | `0xE000ED00` | fabricant, modèle, révision. L'émulateur rend `0x412FC231` (Cortex-M3 r2p1) |
| `STCALIB` | `0xE000E01C` | horloge de référence de SysTick : bit 31 = absente, bits 23:0 = coups en 10 ms. L'émulateur déclare 24 MHz |
| `DEMCR` / `DWT_CTRL` / `DWT_CYCCNT` | `0xE000EDFC` / `0xE0001000` / `0xE0001004` | compteur de cycles du cœur ; absent de l'émulateur |
| `ACTLR` | `0xE000E008` | bit 1 : coupe le tampon d'écriture, pour que la faute d'une écriture tombe sur son instruction |
| `CFSR` / `HFSR` | `0xE000ED28` / `0xE000ED2C` | état des fautes, effacé en écrivant 1 |

Le SDK installe un gestionnaire de faute (exception 3) : une faute née d'une sonde de
`probe` est sautée, toute autre fige le cœur comme avant.

## 8. Écrire ton propre firmware : l'essentiel

1. Image : voir section 2. Le module 0 (et le 1) sont placés par la ROM, il n'y a rien d'autre à faire.
2. Pas de ROM à appeler, tout se pilote par registres.
3. Pour garder l'appareil allumé, ne pas dépasser le test du bouton Power sans le gérer.
4. Écran : init ST7789 ci-dessus, puis écriture directe, sans framebuffer SoC obligatoire.
5. Tester dans l'émulateur : `minirust-emu MONIMAGE.IMG 1000000000 --shot out.ppm`.

## Saut dans un morceau (décodeurs d'origine)

Relevé pendant un appui long sur le firmware d'origine, sur le canal 1 :

- le cœur 0 envoie la commande 11, avec pour donnée la position voulue en millisecondes ;
- le décodeur fait ses déplacements de fichier (105/106, 107/108), puis répond 12 ;
- la commande 4 (`DECODE`) reprend ensuite normalement.

La commande 11 ne doit partir que lorsque le décodeur a répondu au dernier `DECODE`. Le
décodeur met le débit en bits par seconde au décalage +8 de sa fiche ; le MP3 ne le connaît
qu'après la première trame.

## Pack d'images et thèmes

Les images 0 à 67 sont communes. Viennent ensuite 5 thèmes de 313 images, dans le même
ordre : l'image `n` du thème `t` porte le numéro `68 + 313 * t + rang`. Le thème par défaut est
le numéro 1 (images 381 à 693).

## Polices

- `font_ui.bin` : 33 octets par caractère Unicode, 16 lignes de 16 bits puis la largeur.
- `font_small.bin` : 32 octets par caractère, 12 lignes puis la largeur au 25e octet. L'écran
  de lecture s'en sert pour la ligne de format et les tags.
- L'espace n'a pas de largeur dans les fichiers : 8 pixels et 6 pixels, mesurés à l'écran.

## Interruptions et sommeil (cœur 0)

Le firmware installe sa table de vecteurs (`VTOR`, 0xE000ED08, alignée sur 256 octets) puis
n'utilise que trois sources (`sdk/src/interrupts.rs`) :

| Source | IRQ | Rôle |
|---|---|---|
| SysTick | exception 15 | période de 10 ms, compte le temps ; l'émulateur en déduit la fréquence du cœur |
| DMA système | 6 | fin de transfert : masque `0x60000310`, valeur `0x101 << canal` ; à baisser par `0x60000338` |
| Mailbox B vers A | 9 + canal | réveil seulement ; ligne active tant que le message n'est pas lu |

Un bloc DMA audio dure au plus 4088 mots, soit 42 ms à 48 kHz. Le suivant doit partir sous
interruption : le lancer depuis la boucle principale laisse un trou à chaque retard de celle-ci.

`wfi` réveille même sous `cpsid i` si une interruption autorisée est en attente : c'est ce qui
évite de manquer un message arrivé juste avant de dormir. Ne pas armer le canal 0 de la
mailbox, qui porte des messages que personne ne relève pendant la lecture.

## Rétroéclairage (PWM `0x400F0000`)

Relevé sur le firmware d'origine : `+0x00 = 0`, `+0x04 = 0x12C0`, `+0x08` selon le niveau du menu,
`+0x0C = 0x10003` pour allumer et `0x10002` pour éteindre. Niveaux 1 à 5 : `0xD20`, `0x870`,
`0x690`, `0x3C0`, `0xFF0`. Le dernier sort de la suite, et le sens de ce registre reste à établir
sur un vrai lecteur. L'écran garde son image éteint : le délai d'écran ne touche qu'au PWM.
Avant, la broche GPIO2.4 passe en fonction PWM (`0x50010040 = 0x03000100`), l'horloge du PWM
s'ouvre (`CRU 0xA4 = 0x00010000`) et son reset est pulsé (`0xC4 = 0x00800080` puis
`0x00800000`) : voir `sdk/src/backlight.rs`.

## Thèmes

Dans le pack, bleu et or sont inversés par rapport au menu : les places sont 0, 1, 2, 4, 3.

## Pochette et paroles sur l'écran de lecture

Fond 641, qui porte le disque ; l'image 664 en (17,22) l'efface, l'image 642 en (161,50) efface les
tags pour le panneau de paroles. La pochette tient dans un carré de 125 pixels en (17,22). Seul le
JPEG baseline 4:2:0 est affiché ; `cover.jpg` à côté du morceau est ignoré. Sur l'origine, une ligne
`.lrc` s'affiche à la seconde entière de son repère.

## Horloge

Grande horloge : fond 45, chiffres 52 à 61 en x = 60, 102, 182, 224 et y = 72. Réglage : fond 590,
six cases de 40 pixels, flèche 65 au-dessus de la case choisie. Date et heure sont un sous-menu :
affichage, réglage et délai de l'économiseur. Au démarrage, l'heure vient de l'horloge temps
réel (I2C1, voir plus haut) ; si elle ne répond pas ou l'a perdue, de l'heure enregistrée à la
dernière extinction, qu'on lui redonne. Régler l'heure règle aussi la puce. Ensuite le firmware
compte depuis son démarrage (`firmware/src/engine/time.rs`).

## Bluetooth (UART1 `0x400B0000`, alimentation GPIO2.7)

Mise en route de l'origine en activant le Bluetooth (relevée dans l'émulateur sur MINIV400, à
reproduire telle quelle : l'émulateur ignore broches et horloges, le vrai lecteur non) :

1. GRF `0x40` = `0xC0000000` : GPIO2.7 (alimentation du module) en GPIO.
2. GRF `0x48` = `0x000C0000`, `0x00030000` (GPIO2.8 et 2.9 en GPIO), GRF `0xBC` = `0x02000000`,
   puis GRF `0x48` = `0x00030001`, `0x000C0004` : **GPIO2.8 et 2.9 en fonction 1, TX et RX de l'UART1**.
3. CRU `0xC0` = `0x01000100` puis `0x01000000` : reset de l'UART1 (bit 8).
4. CRU `0x84` = `0x20000000` (bit 13) et `0xA0` = `0x02000000` (bit 9) : horloges de l'UART1.
5. CRU `0x38` = `0x00C00040` puis `0x003F0000` : horloge de l'UART sur le quartz, sans division.
6. UART : `0x88` = 7, `IER` = 0, `0xA8` = 1, `MCR` = 0, `0x98` = 1, `0x9C` = 0, `0xA0` = 0, `LCR` = 3,
   `LCR` = `0x83`, `DLL` = `0x0D`, `DLH` = 0, `LCR` = 3, `0x88` = 6, `IER` = 1. 24 MHz / 16 / 13 ≈ 115 200 bauds.
7. GPIO2.7 à 1 : le module s'allume.

Avant le 19/11/2026, seuls la vitesse (6) et l'alimentation (7) étaient faits : sur le vrai lecteur, le
module restait muet. Avec la séquence complète, il répond et trouve les appareils (vérifié le
19/11/2026 : « JBL Soundgear Sense » trouvé en ~25 s).

**Le son vers le casque** : à la connexion, l'origine passe GPIO2.0 à 1 et GPIO2.14 à 0 (GRF `0x40` =
`0x00030000` et `0x44` = `0x30000000` pour les mettre en GPIO). GPIO2.0 aiguille l'I2S vers le module,
GPIO2.14 coupe le jack. Sans cela, sur le vrai lecteur, le casque était connecté mais le son restait sur
le jack ; avec, le son part dans le casque (vérifié le 19/11/2026). Retour au jack : l'inverse.

Trames du **vrai module**, relevées sur un 512 Mo (traces `BT>` / `BT<` de la version `etapes`) :

| Trame | Sens |
|---|---|
| `C0`, `E0` | octets isolés à l'allumage, avant `CV15` |
| `CV15` | prêt (le module simulé envoie `CV1`) |
| `CKKK` | réponse à `CS00` : recherche acceptée |
| `CQSOK` | réponse à `CQ00` pendant une recherche |
| `CQIOK` | réponse à `CQ00` au repos (le module simulé envoie `CQI`) |
| `CSnn<adr>nom`, `CSEN` | appareil trouvé, fin de recherche : comme le module simulé |
| `CH06<adr>` → `CKKK`, `CHOK` | reconnexion à l'appareil appairé, réussie |
| `CQOnn<adr>nom` | réponse à `CQ00` une fois connecté |
| `CYOK` | réponse à `CY0<niveau>` |
| `CCOK`, `CPOK` | le casque demande lecture, pause (le module simulé envoyait `CC00` pour les deux) |
| `CBOK` | le casque demande le morceau suivant ; `CB00` envoyé au module produit aussi `CBOK` |
| `CPER` | réponse à `CP00` envoyé par nous quand le module ne diffuse pas |

**Code de l'origine** (overlays 27, 33, 84 ; analyse du 19/11/2026) : trames d'**une seule** à la fois depuis une
file (le vrai module ne traite pas deux trames collées : nous les espaçons de 120 ms). Lecture et pause vers le
module : `C 0x86 '0' '0' 0` et `C 0x87 '0' '0' 0`, envoyées seulement si le module s'est annoncé par `CV15`
(d'où leur absence face au module simulé, qui dit `CV1`), et seulement à la reprise et à la pause par la touche
du lecteur. `CY0` porte toujours 30 (0x1E) en lecture, 0 à l'arrêt, jamais le volume. `CA..` reçu = précédent
(retour au début après 3 s de lecture, sinon morceau d'avant). `CC` reçu en lecture : l'origine répond `CH00`
puis `CY0 1E`. Le vrai module accuse `C86` par `CKKK`.

**Résolu (23/11/2026)**, sur le vrai lecteur avec un JBL Soundgear Sense : un morceau lancé ou repris
depuis le lecteur restait muet dans le casque. Deux causes. 1) La mise en route du DAC rendait la sortie au
jack (GPIO2.0 = 0, GPIO2.14 = 1) puis la rebasculait vers le module au démarrage de l'horloge audio : le module
ne prenait pas le son. L'origine choisit la sortie à cet endroit selon qu'un casque est connecté ; nous
aiguillons maintenant directement (`cs43131::release_output(vers_bluetooth)`). 2) `C86`/`C87` envoyés à la
reprise et à la pause laissaient le casque muet à la reprise ; sans eux, lancement, pause et reprise
marchent. Nous ne les envoyons plus. À chaque reprise vers le casque, l'I2S est aussi relancée comme à un
changement de morceau. L'écouteur gauche du JBL règle volume et son ambiant dans le casque : il n'envoie
rien au module. Le module répond `CQLOK` à `CQ00` avant reconnexion (liaison perdue, `CQL` chez l'origine).
« Précédent » (`CA`) n'a encore jamais été reçu de ce casque.


Trames relevées sur le firmware d'origine, avec le module simulé de l'émulateur. `<adr>` = 6 octets.

| Sens | Trame | Sens de la trame |
|---|---|---|
| module | `CV1` | prêt, à l'allumage |
| vers module | `CS00\0` | lancer une recherche |
| module | `CSnn<adr>nom` puis `CSEN` | un appareil (`nn` = longueur), fin de recherche |
| vers module | `CQ00\0` | état, environ une fois par seconde |
| module | `CQI` ou `CQOnn<adr>nom` | libre, ou connecté à cet appareil |
| vers module | `CL06<adr>` | connexion, réponse `CLOK` ou `CLER` |
| vers module | `CY0<niveau>\0` | niveau du flux : 0 à la connexion si rien ne joue, le volume au démarrage de la lecture, 0 en pause. Rien quand on change le volume |
| module | `CB00` | bouton suivant du casque |
| module | `CA00` | bouton précédent ; après quelques secondes, retour au début |
| module | `CC00` | relance la lecture. Rien trouvé pour mettre en pause sur l'origine |
| vers module | `CT00\0` | déconnexion, réponse `CTOK`. Déduite du module simulé, pas relevée |

Casque connecté, l'origine ne coupe pas les DAC : elle garde le volume du jack et le règle
toujours avec les touches. On ne sait pas encore si le module reçoit le son en numérique ou
à la sortie des DAC ; ce firmware fait comme l'origine, et envoie en plus `CY0` à chaque
changement de volume. Après la connexion, la barre d'état de l'origine affiche 100 tant que
rien ne joue : un affichage transitoire, sans trame associée.


### Fenêtres du firmware d'origine  [V]

L'écran ne se relit pas : pour assombrir ce qui est affiché, l'origine le redessine en
divisant chaque composante RGB565 par 2 (sous une question Confirmer/Annuler) ou par 8 (sous un
simple message), puis pose la boîte (`0x183`/`0x184`, 240×100 en 40,40). Les pixels rouge pur
`0xF800` de ces boîtes, aux coins, sont transparents. Le SDK le fait avec
`display::set_dim(décalage)` et `Pack::draw_keyed`.
