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
| `0x070/0x078/...` | suite de couples (offset, taille) décrivant les sections |
| `0x1F4` | taille firmware `0x1FCC000` (copie de l'en-tête à cet offset) |
| `0x1F8` | magic `RKnanoFW` |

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

## 4. Carte mémoire

| Adresse | Rôle | Source |
|---|---|---|
| `0x00000000` | boot ROM (cœur 0) / alias RAM (cœur 1) | [T] |
| `0x01000000–0x0105FFFF` | RAM du cœur 1 | [T] |
| `0x03000000–` | SRAM système | [V] pile, data, code |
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
`0x0307A000` plus la pochette au-dessus. Sa pile (`0x03070000–0x0307A000`) garde au moins
8 Ko de marge pendant la lecture.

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

Disposition du stockage interne, identique sur les deux :

| LBA | Contenu |
|---|---|
| `0x40` + n×`0x400` (n = 0..4) | IDB : magic `0xFCDC8C3B`, `NANO` à `+0x20A` [T] |
| `0x2000` | slot firmware 1, puis slot 2 |
| `0x42000` | bloc `SAVE`, 16 secteurs : `"SAVE"` + version firmware + réglages (langue à `+0x10`) |
| `0x42010–0x96407` | index de la médiathèque : il désigne les fichiers par position, il devient faux si le volume change |
| `0xA6000` | MBR, une partition à +`0x40` (type `0x0B`) |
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
| GPIO2.6 | maintien de l'alimentation : à 0, l'appareil s'éteint |
| GPIO0.11 | détection SD, **actif bas** |
| GPIO2.4 | PWM rétroéclairage [T] |
| GPIO0.13 / GPIO2.8 | prise 3,5 mm / 4,4 mm [T] |

### SARADC et touches  [V]

Résultat `+0x00` (10 bits), statut `+0x04` (bit 0 occupé), contrôle `+0x08` :
bits 2:0 canal, bit 3 alimentation, bit 4 START, bit 5 activation IRQ, bit 6 fin de conversion.

Canal 0, batterie : `mV = (val × 2) × 2500 / 1024`. Sous 3400 mV hors USB, le firmware s'éteint.

Canal 1, échelle de résistances (seuils lus dans le firmware, `0x03062854`) :

| Lecture | Touche | Code interne |
|---|---|---|
| 0–69 | Volume + | `0x8` |
| 70–183 | Volume − | `0x4` |
| 200–319 | Lecture / OK | `0x40` |
| 320–409 | Menu | `0x2` |
| 450–549 | Retour | `0x1000` |
| > 1000 | aucune | `0` |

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

### DW-MMC  [V]

Contrôleur Synopsys standard. Points propres à ce firmware :

- transferts par interruption, 16 mots par `RXDR`/`TXDR` ;
- le driver **préremplit la FIFO avant** d'envoyer une commande d'écriture ;
- `INTMASK = 0x283C`, `FIFOTH = 0x300F0010`.

### CRU  [V]

`+0x00/+0x04/+0x08` configuration PLL. Le bit 10 de `+0x04` indique le verrouillage.
Tick système 96 MHz après init.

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
La balance passe par un volume différent sur chaque puce [?]. L'égaliseur, lui, est appliqué au PCM par le logiciel.

Non émulé pour l'instant : prises jack, contrôleur USB. La présence du câble est le bit 1 de `0x500100E8` (GRF) : seul, il déclenche la charge, le menu USB de l'origine attend en plus une énumération par un PC.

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
5. Tester dans l'émulateur : `echo-cli MONIMAGE.IMG 1000000000 --shot out.ppm`.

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
