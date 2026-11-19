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
