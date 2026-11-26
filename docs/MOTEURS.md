# Moteurs d'exécution, de son et de rendu — conception

État : **validée le 19/11/2026** (décisions en fin de document), rien n'est encore écrit. Ce document dit ce qu'on veut, dans
quelles limites, et dans quel ordre on y va sans jamais perdre une fonction en route.

## 1. Pourquoi

Aujourd'hui, tout tient dans une seule boucle, et elle est éclatée dans les écrans :

- chaque écran (`ui/screens/*.rs`) a sa propre boucle `loop { … ctx.gesture() … }` et ne rend
  la main qu'en sortant ; ouvrir un écran depuis un autre empile ces boucles ;
- `Context::gesture()` fait tout le reste en passant : son (`player.tick`), batterie,
  Bluetooth, console USB, minuteries, puis dort (`wfi`) s'il n'y a rien ;
- chaque écran décide seul quoi redessiner et quand (`draw_screen`, `draw_state`,
  `draw_position`…), avec ses coordonnées en dur.

Conséquences vues sur le vrai lecteur : un travail long à un endroit (dessin, médiathèque,
pochette) retarde tout le reste, le son en premier ; rien ne dit qui consomme quoi (les mesures
`BOUCLE` sont bricolées et se sont révélées trompeuses) ; le même genre de redessin est écrit
dix fois, avec des oublis.

## 2. Limites à respecter

| Limite | Valeur | Conséquence |
|---|---|---|
| Code | 148 Ko, 137 Ko utilisés (150 Ko en `etapes`) | pas de générique qui se multiplie, `dyn` plutôt que monomorphisation ; viser un code *plus petit* qu'aujourd'hui |
| RAM | 288 Ko de données, ~258 Ko pris (dont 128 Ko d'anneau son) | pas de tampon d'image complet (320×170×2 = 106 Ko) ; tout est statique |
| Allocation | aucune | arbres et files de taille fixe, connus à la compilation |
| Cœurs | cœur 1 = décodeur d'origine, cœur 0 = tout le reste | l'ordonnanceur ne gère que le cœur 0 |
| Temps réel dur | sortie audio par DMA sous interruption (`feeder`), SysTick, mailbox | restent des interruptions ; l'ordonnanceur ne fait que le temps réel « mou » |

Choix qui en découle : un ordonnanceur **coopératif** (une seule pile, des tâches qui rendent la
main d'elles-mêmes), pas de noyau préemptif ni d'`async` (taille du code, piles multiples).

## 3. Vue d'ensemble

```
                interruptions : DMA audio, mailbox, SysTick, USB
                              │ réveillent
┌─────────────────────────────▼──────────────────────────────────┐
│ Moteur d'exécution : tâches, priorités, échéances, budgets,      │
│ mesures, vitesse du cœur, sommeil                                │
├────────────┬────────────┬────────────┬───────────┬──────────────┤
│ Son        │ Entrées    │ Console USB│ Interface │ Fond         │
│ (player,   │ (boutons,  │ (etapes)   │ navigateur│ (médiathèque,│
│ stream,    │ gestes,    │            │ + moteur  │ pochette,    │
│ codec)     │ jack, BT)  │            │ de rendu  │ paroles)     │
└────────────┴─────┬──────┴────────────┴─────▲─────┴──────────────┘
                   │ événements (file fixe)  │
                   └─────────────────────────┘
```

Trois idées seulement :

1. **Les tâches** font chacune un petit morceau de travail puis rendent la main.
2. **Les événements** relient les tâches : une touche, un morceau qui change, une batterie
   qui baisse deviennent des messages dans une file, au lieu d'appels croisés.
3. **L'interface** ne boucle plus : le navigateur garde une pile d'écrans, chacun réagit aux
   événements et marque ce qui a changé ; le moteur de rendu redessine.

## 4. Moteur d'exécution

### Tâches

```rust
pub trait Task {
    /// Fait un morceau de travail, sans dépasser `budget`, et dit quand revenir.
    fn run(&mut self, sys: &mut System, budget: Budget) -> Next;
}

pub enum Next {
    Now,            // encore du travail tout de suite
    At(Instant),    // rien avant cette heure (minuterie)
    OnEvent,        // rien tant qu'aucun événement ne la concerne
}
```

`System` donne accès à l'horloge, à la file d'événements et aux demandes de vitesse ; les
données de chaque moteur restent dans sa tâche (plus de grand `Context` partagé par tous).

### Priorités

Une classe par tâche, servie dans cet ordre ; dans une classe, la plus en retard d'abord.

| Classe | Tâches | Budget par passage | Remarque |
|---|---|---|---|
| 0 Son | moteur son | jusqu'à ce que l'anneau soit assez plein | échéance calculée sur le remplissage de l'anneau |
| 1 Entrées | boutons, jack, Bluetooth | ~1 ms | une touche doit répondre en moins de 30 ms |
| 2 Interface | navigateur + rendu | 8 ms par tranche | découpée : une liste longue se dessine en plusieurs passages |
| 3 Fond | médiathèque, pochette, paroles | ce qui reste | ne passe que si rien d'autre n'est dû |

**Mode diagnostic** (`etapes`) : la console USB passe en classe 0 *avec un budget minuscule*
(lire les commandes, vider le port : quelques dizaines de µs). C'est ton « USB > musique » sans
risque de couper le son : elle passe en premier mais ne peut pas le priver.

Garde-fou : si la classe 0 n'a pas été servie depuis trop longtemps (anneau sous un seuil),
la tâche en cours est signalée (ligne de trace, comme la sonde `coince`) au lieu de couper le son
en silence.

### Mesures intégrées

Le moteur chronomètre chaque passage de chaque tâche : temps total, nombre de passages, plus
long passage, retard sur l'échéance. Une ligne par tâche toutes les 2 s sur le port en mode
diagnostic, et la commande `taches` dans la console. Cela remplace `engine/profile.rs` et ses
mesures trompeuses.

### Vitesse du cœur et sommeil

Les tâches *demandent* un niveau (`Perf::Low`, `Perf::High`) au lieu d'appeler
`set_core_clock` : le son demande `High` en lecture, la médiathèque aussi pendant un scan.
Le moteur applique le plus haut niveau demandé (un seul endroit, déjà prêt : `clock::set_core_clock`)
et, quand plus rien n'est dû, dort (`wfi`) jusqu'à la plus proche échéance ou une interruption.
C'est aussi là qu'on pourra essayer 96 MHz en lecture, mesures à l'appui.

## 5. Moteur son

Regroupe ce qui existe (`engine/playback/*`, `engine/codecs/*`) derrière une seule tâche et une
API de commandes ; les écrans ne touchent plus au lecteur directement.

- **Commandes** (file) : `Play(index)`, `Pause`, `Seek(ms)`, `Next`, `Previous`, `Hold`.
- **État publié** (lecture seule pour l'interface) : morceau, position, durée, format, pause.
- **Événements** : `TrackChanged`, `Paused`, `Ended`, `Unreadable`, `CoverReady`.
- **Échéance** : calculée à chaque passage d'après le remplissage de l'anneau (temps restant
  avant qu'il soit vide, moins une marge) ; c'est elle qui donne sa priorité réelle au son.
- La pochette devient une tâche de fond, plus un morceau de `Player::advance`.

## 6. Moteur de rendu

### Composants avec cycle de vie

```rust
pub trait Component {
    /// Une fois, à l'ouverture de l'écran : place et taille.
    fn mount(&mut self, area: Rect, cx: &mut RenderCx);
    /// À chaque événement : met à jour l'état, marque les zones changées.
    fn update(&mut self, event: &Event, cx: &mut RenderCx);
    /// Dessine ce qui touche `clip`, et rien en dehors.
    fn draw(&self, clip: Rect, painter: &mut Painter);
    /// À la fermeture de l'écran.
    fn unmount(&mut self, _cx: &mut RenderCx) {}
}
```

- Les composants sont des **champs** de leur écran (pas d'arbre alloué) ; l'écran les liste
  dans l'ordre de superposition (fond d'abord).
- `update` ne dessine jamais : il appelle `cx.invalidate(rect)`.
- Le moteur garde une **liste fixe de zones sales** (8, fusionnées si elles se recouvrent ; au
  delà, tout l'écran) et, dans la tranche de l'interface, redessine chaque zone en appelant
  `draw` des composants qui la touchent, du fond vers le dessus.
- `Painter` est le seul à parler à l'écran (`sdk::display`) : il découpe chaque dessin à la zone,
  regroupe les fenêtres, et garde l'attente `DRAIN_US` du VOP en un seul endroit.

### Sans tampon d'image

Pas de mémoire pour une image complète : chaque composant sait redessiner n'importe quel
morceau de lui-même directement à l'écran (le fond est une image du paquet, redessinable par
morceau ; les textes se recomposent). Pour éviter le scintillement d'un texte qui défile, un
petit tampon de **bande** (320 × 16 pixels, 10 Ko) permet de composer une ligne avant de
l'envoyer.

### Mise en page

Pas de moteur générique (trop de code) : des aides `Rect::split_rows`, `split_columns`,
`inset`, `align` appelées dans `mount`, avec les mesures du thème (`ui/theme.rs`). Les
coordonnées relevées sur l'origine restent dans le thème, en un seul endroit.

### Écrans et navigateur

```rust
pub trait Screen {
    fn enter(&mut self, cx: &mut UiCx);       // monte ses composants
    fn event(&mut self, event: &Event, cx: &mut UiCx) -> Nav;
    fn leave(&mut self, cx: &mut UiCx);
}
pub enum Nav { Stay, Push(ScreenId), Pop, Home }
```

Le navigateur garde la pile des écrans ouverts (taille fixe) et remplace les boucles
imbriquées d'aujourd'hui. Les écrans sont un `enum` de structures connues à la compilation
(pas d'allocation) ; un seul vit à la fois en mémoire, sauf ceux qu'on superpose (volume,
dialogues), qui sont petits.

## 7. Mémoire et chargement à chaud (plus tard)

Pas tout de suite, mais la conception le prévoit :

- **Zones nommées** au lieu de mémoire empruntée en douce (l'anneau son sert déjà de mémoire
  de travail à la médiathèque, la RAM du cœur 1 de zone d'attente au chargement USB) : un petit
  registre dit qui tient quoi, et refuse les doubles emplois.
- **Modules chargés** : le code est à 137 Ko sur 148. Les écrans rares (réglages de l'heure,
  égaliseur personnalisé, explorateur) pourraient devenir des modules chargés depuis la flash
  à la demande dans une zone réservée, comme les décodeurs du cœur 1, puis par USB en mode
  diagnostic (suite logique de `charger`).

## 8. Migration, sans perdre de fonction

Chaque étape compile, garde tout ce qui marche, et se vérifie avant la suivante :
**son identique à l'octet près** dans l'émulateur (comme pour la copie par blocs), **captures
d'écran identiques** de chaque écran avant/après (parcours automatique de l'explorateur), puis
essai sur le vrai lecteur par chargement USB.

1. **Moteur d'exécution, sous l'existant.** `System` + tâches pour son, entrées, batterie,
   Bluetooth, console ; `Context::gesture()` appelle le moteur au lieu de tout faire lui-même.
   Les écrans ne changent pas. Gain immédiat : mesures fiables par tâche, priorité au son.
2. **Événements et moteur son.** Les écrans passent par les commandes et l'état publié du son
   au lieu de `ctx.player`. Pochette en tâche de fond.
3. **Moteur de rendu et premier écran.** `Painter`, zones sales, composants, et la commande
   `capture` en `etapes` ; on porte l'horloge, puis l'écran de volume (superposé) pour valider
   l'ensemble.
4. **Navigateur, puis les écrans un par un** : lecture, listes (médiathèque, explorateur,
   menus), réglages, horloge… Chaque écran porté passe la comparaison de captures.
5. **Vitesse à la demande** et essai de la lecture à 96 MHz, mesures par tâche à l'appui.
6. **Mémoire nommée, puis modules chargés**, si la place du code l'exige.

## 9. Décisions (19/11/2026)

- **Le mode diagnostic reste une version à part** (`etapes`) : l'image de production ne garde
  ni console, ni sonde, ni mesures. Tout ce qui sert au diagnostic est sous
  `cfg(feature = "etapes")`, y compris la classe « console » de l'ordonnanceur.
- **Scintillement : on verra après.** Le rendu part sans bande pour l'affichage normal.
- **Capture d'écran par USB, en `etapes` seulement.** L'écran ne se relit pas, mais le moteur
  de rendu sait redessiner n'importe quelle zone : `Painter` a deux cibles, la dalle et un tampon
  de bande (320 × 16 pixels, 10 Ko, présent seulement en `etapes`). La commande `capture`
  redessine l'écran bande par bande dans ce tampon et l'envoie au PC, qui reconstitue l'image.
  Le même tampon servira plus tard contre le scintillement, si besoin.
- **Premier écran porté : un écran simple** pour roder le moteur, l'horloge (plein écran,
  redessinée chaque seconde : elle éprouve les zones sales), puis l'écran de volume (superposé
  à un autre). L'écran de lecture viendra une fois le moteur rodé.

## 10. Son sur le cœur 1 — mesures et conception proposée (23/11/2026)

Demande : faire tout le traitement du son sur le cœur 1 (égaliseur, filtres…), avec un moteur
d'exécution propre à ce cœur, en s'aidant de pilotes et décodeurs libres.

### Mesures (vrai lecteur, cœur à 232 MHz, relevé `JCA%EG TLMD`, console `joue`, `eg`)

| Format | Cœur 1 : décodage | Cœur 0 : son, sans égaliseur | avec égaliseur (préréglage 1) |
|---|---|---|---|
| MP3 320 kb/s, 44,1 kHz | ~8 % (77 × 2 ms / 2 s) | 1–2 % | 28 % |
| FLAC 44,1 kHz / 16 bits | ~10 % (19 × 11 ms / 2 s) | 5 % | 31 % |
| FLAC 48 kHz / 16 bits | ~11 % (21 × 11 ms / 2 s) | 5 % | 34 % |

- Le cœur 1 est libre ~90 % du temps : il a toute la place pour le traitement du son.
- L'égaliseur coûte ~27 points du cœur 0. Le calcul seul (5 filtres en cloche par voie,
  multiplications 64 bits matérielles `SMLAL`, vérifié au désassemblage) devrait en coûter ~8 :
  le reste vient de l'appel échantillon par échantillon (`Sink::push_16`, passage dans l'anneau
  à chaque trame). C'est lui qui oblige à jouer à 232 MHz : à 96 MHz il prendrait ~70 % du cœur.
- Pas de FLAC haute résolution dans la bibliothèque : 24 bits / 96 kHz reste à mesurer avec un
  fichier d'essai.

### Ce qui contraint

- Le cœur 1 exécute un **programme complet de l'origine** par format (10 décodeurs, 641 Ko) qui
  sert la mailbox (`engine/codecs/stock.rs`). On ne peut rien glisser à côté : faire tourner notre
  code sur le cœur 1, c'est remplacer ce programme, format par format.
- RAM du cœur 1 : 384 Ko (`core1::RAM_BYTES`), code et données compris. Pas de FPU, pas de DSP
  (Cortex-M3) : tout en entiers, `SMULL`/`SMLAL` pour le 64 bits.
- Aucun pilote libre pour le SoC RKnano ; pour le DAC, le pilote Linux `cs43130.c` (qui gère le
  CS43131) sert de référence aux registres de filtre et de volume — rien à exécuter sur le cœur 1.

### Proposition, par étapes vérifiables

1. **Égaliseur par blocs, sur le cœur 0 (tout de suite, petit).** Filtrer un bloc entier
   (forme directe II transposée, sections déroulées, coefficients et historique en registres)
   avant de le pousser dans l'anneau, au lieu d'un appel par échantillon. But : de 27 à moins de
   10 points, sans rien changer au son (sortie comparée octet par octet dans l'émulateur, `audio`).
   Gain immédiat, et c'est ce code-là qui partira ensuite sur le cœur 1.
2. **Notre programme sur le cœur 1 (preuve).** Un second binaire Rust lié pour la RAM du cœur 1,
   chargé comme les décodeurs d'origine, qui parle **le même protocole mailbox** : le cœur 0 ne voit
   pas la différence. Premier format : WAV (trivial), avec l'égaliseur par blocs appliqué sur le
   cœur 1. Petit moteur d'exécution propre au cœur 1 : une boucle qui sert la mailbox, décode,
   puis passe les étapes de traitement (égaliseur, filtres, volume numérique) dans l'ordre.
3. **Décodeurs libres, un format à la fois.** MP3 (minimp3, en C via `arm-none-eabi-gcc`, ou un
   portage Rust `no_std`), puis FLAC. Chaque décodeur est validé dans l'émulateur contre le
   décodeur d'origine (même fichier, son comparé), puis mesuré sur le vrai lecteur. Tant qu'un
   format n'est pas couvert, son décodeur d'origine reste : rien ne se perd.
4. **Le cœur 0 ne fait plus que l'interface et les fichiers** ; le son pourrait alors jouer à
   96 MHz (étape 5 de la feuille de route), ce qui allonge l'autonomie.

### Étape 1 faite (23/11/2026)

`Equalizer::process_frames` : filtre après filtre sur des blocs de 128 trames, mémoire en
registres. Sortie identique au bit près à l'ancien chemin (202 755 trames comparées sur le PC :
tous les préréglages, personnalisé compris, à 44,1, 48 et 96 kHz, blocs de 1 à 1000 trames).
Vrai lecteur, FLAC 48 kHz, préréglage 1 : cœur 0 à **23 %** au lieu de 34 % (5 % sans
égaliseur) ; l'égaliseur passe de ~29 à ~18 points. Essayés sans effet mesurable : rétroaction
en additions pure (`SMLAL` seul). Il reste ~87 cycles par échantillon et par filtre, plus du
double du calcul : le Cortex-M3 n'a pas de cache et le code tourne en RAM, c'est la puce. Pour
aller plus loin, il faut moins de travail par échantillon ou un autre cœur : le cœur 1, libre à
~90 %, est la suite (étape 2).

### Étape 2 : validée dans l'émulateur (23/11/2026)

`firmware/core1` : notre programme du cœur 1 (WAV + égaliseur par blocs), rangé dans l'image
sous le n° 11. Il parle le protocole mailbox de l'origine, et le canal 3 sert aux réglages de
l'égaliseur. Choix du chemin : console `coeur1 wav on|off` (version `etapes`), ou fonction
`coeur1_wav` pour l'émulateur, qui n'a pas de console. Essai : un WAV de 20 s (44,1 kHz,
données à l'octet 246), joué en entier. Sans égaliseur, la sortie des DAC est identique au
fichier, octet pour octet. Avec un préréglage, elle est identique à celle du cœur 0.
L'essai a aussi trouvé un défaut de notre lecteur WAV du cœur 0 : une trame coupée au bout du
premier secteur, d'où 2 octets perdus et gauche/droite inversées ensuite. Il est corrigé
(`wav_source.rs`, `read_all` sur des trames entières). Reste : la mesure sur le vrai lecteur.

### Décisions (23/11/2026)

- **D'abord l'égaliseur par blocs** sur le cœur 0 (étape 1).
- **Tous les formats à terme** : les dix décodeurs d'origine seront remplacés un par un ; tant
  qu'un format n'est pas couvert, son décodeur d'origine reste.
- **Décodeurs libres en C éprouvés**, compilés avec `arm-none-eabi-gcc` et appelés depuis le
  Rust du cœur 1. Pour le MP3, Helix (virgule fixe) plutôt que minimp3 (flottants : le
  Cortex-M3 n'a pas de FPU).

### Étape 3 commencée : MP3 par Helix (23/11/2026, émulateur)

`firmware/core1/helix/` (RealNetworks, licence RPSL : libre, incompatible avec la GPL), plus un
bloc Cortex-M3 dans `assembly.h` et `c/mp3_reset.c` (remise à zéro après un saut). Autour,
`core1/src/mp3.rs` : étiquette ID3v2, en-tête Xing/Info ou VBRI, durée, débit moyen, saut par
la table Xing ou en proportion, mono recopié des deux côtés. Code du cœur 1 : 48 Ko. Pour le
loger, la zone des décodeurs commence à `0x190000` au lieu de `0x200000` (1 088 Ko, toujours
hors de la section firmware déclarée par l'en-tête, qui finit à `0x185BBC`).

Fidélité par rapport à ffmpeg, sortie des DAC dans l'émulateur, 20 s :

| Fichier | Décodeur d'origine | Helix |
|---|---|---|
| CBR 128 kbit/s, sans Xing | 62,1 dB | 87,5 dB (écart max 1) |
| VBR LAME (Xing) | 62,3 dB | 87,9 dB |
| mono 44,1 kHz 64 kbit/s | 63,5 dB | 87,1 dB |
| vrai fichier 320 kbit/s, pochette | 61,0 dB | 82,2 dB |

Écrans identiques à ceux du décodeur d'origine (durée, débit moyen VBR, position). Ouvert :
après un saut en avant (Moins maintenu 2 s), on arrive au même endroit que l'origine en VBR
(16,45 s contre 16,24 s), mais bien plus loin en CBR (16,5 s contre 8,5 s). Le 22,05 kHz n'est
joué par aucun des deux décodeurs : notre cœur 0 n'accepte que 44,1 kHz et plus (`stream.rs`,
`fn rate`). Pas encore de suppression du délai de l'encodeur (enchaînement sans blanc).

## 11. Notre propre échange entre les cœurs (conception, 23/11/2026)

Demande : ne plus imiter le protocole des décodeurs d'origine pour notre programme du cœur 1,
et faire remplir l'anneau du son par le cœur 1, pour décharger la RAM et le temps du cœur 0.

### Ce que coûte le protocole d'origine

- Un seul emplacement par canal de mailbox : d'où l'attente de 2 ms avant chaque `DECODE`
  (`DECODE_QUIET_MS`), et des allers-retours pour chaque lecture de fichier.
- Un bloc par échange : le cœur 1 décode puis attend, le cœur 0 recopie le son dans l'anneau
  (et l'égalisait, jusqu'à l'étape 2).
- Pas de lecture anticipée : le cœur 1 attend le stockage à chaque bloc.
- Programme rechargé à chaque morceau (RAM remise à zéro) : rien ne survit d'une piste à
  l'autre.

### Faits qui guident la conception

- L'anneau du son : 32 768 mots, **128 Ko** de la SRAM du cœur 0 (640 Ko en tout). Il sert
  aussi de mémoire de travail à la médiathèque et à `ecritest` (`ring::scratch`).
- RAM du cœur 1 : 384 Ko, à `0x01000000` pour les deux cœurs. Notre programme en prend ~120 Ko
  (48 Ko de code, 70 Ko de données, la pile).
- Le DMA principal lit la RAM du cœur 1 : l'origine y copie le son décodé par son canal 0.
  Le canal 5 (vers l'I2S, handshake n° 2) peut donc lire un anneau placé là.
- Le cœur 1 a son propre DMA (DMA 2, `0x01070000`, IRQ 40). S'il a le handshake de l'I2S, le
  cœur 1 pourrait tenir la sortie seul : **non vérifié**.

### Proposition

**Mémoire partagée dans la RAM du cœur 1**, décrite par un bloc d'en-tête à une adresse fixe
(magique, version, adresses et tailles des zones), pour que le cœur 0 n'ait aucune adresse
codée en dur :

| Zone | Taille | Écrit par | Lu par |
|---|---|---|---|
| anneau du son (mots 32 bits, G puis D) | 128 Ko | cœur 1 | DMA vers l'I2S |
| tampon du fichier (anneau d'octets) | 32 Ko | cœur 0 | cœur 1 |
| état : position, durée, débit, fréquence, bits, fin, erreur | < 64 o | cœur 1 | cœur 0 |
| file de commandes : ouvrir, saut, pause, égaliseur, volume, arrêt | < 256 o | cœur 0 | cœur 1 |

Les index de lecture et d'écriture de chaque anneau vivent dans l'en-tête, chacun écrit par
un seul cœur : pas de verrou. La mailbox ne sert plus que de sonnette (« il y a du nouveau »).

**Rôles :**
- Cœur 0 : l'interface et les fichiers. Il remplit le tampon du fichier par grosses lectures
  (16 secteurs d'une commande), pousse les commandes, lit l'état pour l'affichage, et relance
  le DMA de l'I2S sur la partie prête de l'anneau (quelques mots par interruption).
- Cœur 1 : décode, égalise, applique le volume numérique, écrit l'anneau, signale la fin.

**Programme résident** : chargé une fois, il sert tous nos formats ; l'anneau survit au
changement de morceau (base de l'enchaînement sans blanc). Un format encore servi par un
décodeur d'origine décharge notre programme et reprend l'ancien chemin, anneau du cœur 0
compris, jusqu'à son remplacement.

### Étapes, chacune vérifiable

1. **En-tête et commandes** : notre programme parle la nouvelle API, l'anneau reste côté
   cœur 0 (le cœur 0 recopie encore). Son comparé octet par octet au chemin actuel (WAV, MP3).
2. **Anneau dans la RAM du cœur 1**, DMA de l'I2S pointé dessus. Émulateur, puis vrai lecteur
   (le DMA lit-il la RAM du cœur 1 au rythme voulu, sans gêner le cœur 1 ?).
3. **Programme résident** et changement de morceau sans recharger ; saut et pause par
   commande.
4. **Mesure sur le vrai lecteur** : charge des deux cœurs, avant et après.
5. **Mémoire du cœur 0** : la médiathèque reçoit sa propre zone (ou emprunte la RAM du
   cœur 1 hors lecture) ; les 128 Ko de l'anneau ne sont rendus qu'une fois le dernier
   décodeur d'origine remplacé.
6. Plus tard, à essayer : DMA 2 du cœur 1 vers l'I2S, pour que le cœur 0 ne touche plus du
   tout au son.

### Étape 1 faite dans l'émulateur (23/11/2026)

`engine/codecs/core1_api.rs` (compilé par les deux programmes) : en-tête de mots à
`0x01038000`, anneau du son de 64 Ko à `0x01039000`, tampon du fichier de 64 Ko à
`0x01049000`. Les données du cœur 1 passent de 256 à 96 Ko (pile en haut, à `0x01038000`).
Commandes : `OPEN` (état `OPENED`, rien n'est décodé), `EQUALIZER`, `PLAY`, `SEEK`, `STOP`.
L'égaliseur arrive donc avant le premier bloc. Côté cœur 0, `engine/codecs/ours.rs`
(`OurCodec`, mêmes fonctions que `StockCodec`, `Source::Ours` dans `stream.rs`) remplit le
tampon par lectures de 16 secteurs au plus, quand 8 Ko au moins sont libres. Il recopie le son
dans son propre anneau, et le DMA reste sur cet anneau jusqu'à l'étape 2. `stock.rs` a
retrouvé son état d'avant (plus de canal 3).

Vérifié, sortie des DAC : WAV identique au fichier ; WAV avec égaliseur identique au chemin
du cœur 0, dès le premier bloc ; quatre MP3 (CBR, VBR, mono, vrai fichier) identiques au bit
près à l'ancien échange. Sauts : mêmes arrivées qu'avant. L'écart avec l'origine en CBR vaut
un pas d'avance rapide (8 s, `SEEK_STEP_MS`), comme entre CBR et VBR chez l'origine : c'est le
nombre de répétitions de l'appui long qui varie, pas le décodeur. Reste à mesurer sur le vrai
lecteur. Le cœur 1 tourne en boucle sans dormir quand il n'a rien à faire : à revoir à
l'étape 4 (consommation).

### Étape 2 faite dans l'émulateur (23/11/2026)

`playback/ring.rs` a deux emplacements : la SRAM du cœur 0 (décodeurs d'origine, WAV du
cœur 0) ou l'anneau partagé du cœur 1, compteurs compris (`W_PCM_READ`, `W_PCM_WRITE`).
`Stream::open` choisit l'emplacement, sortie au repos (`ring::use_core1`). Le DMA de l'I2S
lit donc directement la RAM du cœur 1 (`feeder` inchangé), et `OurCodec` ne recopie plus
rien. Pendant un saut, la sortie ne repart pas tant que le cœur 1 n'a pas rendu le début du
nouveau son (`OurCodec::holding`). Elle repart alors de `W_PCM_START`, sans l'ancien son
écrit entre-temps.

Vérifié, sortie des DAC : WAV, WAV avec égaliseur et quatre MP3 identiques au bit près à
l'étape 1. Saut : même arrivée (16,1 s), sans trou ni ancien son. Les 128 Ko de l'anneau du
cœur 0 restent réservés pour les décodeurs d'origine (étape 5).

**À vérifier sur le vrai lecteur** : le canal 5 du DMA est réglé « source sur le maître
AHB 0 » (`CTL_LO = 0x00909125`). L'origine lit la RAM du cœur 1 par son canal 0, mais nous ne
savons pas par quel maître. Si le son reste muet ou haché avec `coeur1 … on`, c'est la
première piste.

### Décidé (23/11/2026)

- **Anneau du son réduit (32 à 64 Ko), réserve surtout en octets compressés** (tampon du
  fichier de 64 Ko et plus). Raisons : 32 Ko de son décodé à 44,1 kHz ne durent que 0,09 s,
  contre 0,8 s pour du MP3 à 320 kbit/s. Tout réglage appliqué avant l'anneau s'entend avec
  le retard de l'anneau, et la RAM du cœur 1 doit garder de la place pour les décodeurs à
  venir. Tailles finales réglées par la mesure sur le vrai lecteur (étape 4).
- **Le volume réglé par l'utilisateur reste dans les DAC** (immédiat, sans délai d'anneau). Le
  cœur 1 aura un gain numérique réservé aux fondus (pause, saut, changement de morceau), au
  ReplayGain et, si nécessaire, au Bluetooth, dont le son ne passe pas par les DAC.

### MP3 sur le cœur 1, vrai lecteur (24-25/11/2026)

Version `etapes`, console `coeur1 mp3 on`, son par les DAC et en Bluetooth : lecture,
enchaînement des morceaux, avance et retour rapides, changement d'égaliseur, tout s'entend
comme prévu. Le DMA lit bien la RAM du cœur 1 (canal 5, maître AHB 0). Le WAV sur le cœur 1
n'a pas encore été essayé sur le vrai lecteur.

Deux pièges trouvés en chemin :

- **Gel au changement de morceau** : la pile du cœur 0 (40 Ko, 0x03079000-0x03083000)
  descendait jusqu'à 49 Ko et écrasait la table des interruptions, en fin de code. L'état du
  lecteur (`Context`) vit désormais dans une variable statique : 27,9 Ko au plus, mesuré sur
  le vrai lecteur par la commande console `pile`. À surveiller après tout ajout de grosses
  variables locales (plus gros cadres : `Player::start` 6,3 Ko, `library::update` 4,6 Ko).
- **Allumer le cœur 1 trop tôt** (`core1::hold`, avant d'ouvrir le stockage) laisse le vrai
  lecteur écran noir ; après, aucun souci. Le trou RST efface toute la RAM, celle du cœur 1
  comprise : une « boîte noire » en RAM ne survit pas à un redémarrage.

Le cœur 1 est mis en sommeil (commande `PARK`) avant d'être arrêté, pour ne jamais être
coupé au milieu d'un accès à la mémoire partagée.

### FLAC sur le cœur 1 (25/11/2026)

`firmware/core1/src/flac.rs`, sur notre décodeur en Rust (`firmware/decoders`, identique au
bit près à ffmpeg). Le bloc d'échantillons (4608 par voie au plus, 36 Ko) est pris dans la
réserve du C (`alloc`), libre puisqu'un morceau FLAC ne crée jamais le décodeur MP3. Les
trames sont rendues par tranches de 1152. Le saut vise d'après la taille du fichier, se
corrige par le numéro de la trame trouvée, puis décode jusqu'à l'échantillon voulu. Un FLAC
refusé (plus de deux voies) repasse par le décodeur d'origine.

Émulateur : lecture et saut identiques au bit près au décodeur d'origine (44,1 et 48 kHz).
Vrai lecteur (`coeur1 flac on`) : lecture, saut, égaliseur et enchaînement validés à l'écoute.

### Charge des cœurs, vrai lecteur (25-26/11/2026)

MP3 et FLAC passent d'office par notre programme du cœur 1 (commande `coeur1` pour revenir à
l'origine, version `etapes`).

- **Pas de compteur de cycles** : `DWT_CTRL` vaut 0x4F000000 (`NOCYCCNT` levé). Le cœur 1
  mesure son travail avec son SysTick (24 bits, sans interruption, étendu sur 32 bits par
  logiciel). Il avance d'environ 348 millions par seconde, régulièrement, alors que le cœur 0
  annonce 232 MHz : horloge du cœur 1 à confirmer. La charge est un rapport, juste quelle
  que soit cette fréquence. Les 32 bits font le tour en ~12 s.
- **Mesures** (câble USB branché, console active) :

| | Cœur 0 | Cœur 1 | Pile du cœur 0 au plus |
|---|---|---|---|
| MP3 320 kbit/s | ~10 % (écran allumé) | 12,5 % | 26,5 Ko / 40 Ko |
| FLAC 16 bits 44,1 kHz | ~5 % éteint, ~9,5 % allumé | 12 % | 29,2 Ko / 40 Ko |
| Avance rapide (FLAC) | ~19 % | 9 à 11 % | — |

- **Mode debug** (version `etapes`, Réglages système, dernière entrée, non enregistré) : ligne
  `C0 x% C1 y% Pz K/40K` en haut de l'écran, refaite toutes les 2 s (`ui/debug_overlay.rs`).
