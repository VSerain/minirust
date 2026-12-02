# Réécriture du firmware en Rust

Objectif : retrouver toutes les fonctions du firmware d'origine dans `firmware/`,
en s'appuyant sur `sdk/`. Méthode : implémenter une fonction, puis la comparer au
firmware d'origine dans l'émulateur (écran, trames, son mesuré).

## Deux époques : fidèle à l'origine, puis au-delà

**Jusqu'au tag `parite-origine`** (commit `2caf811`), le but était de refaire l'origine à
l'identique ; les quelques écarts de cette époque sont marqués « Choix voulu » dans le
tableau ci-dessous. Ce tag est le point de repère pour qui veut un firmware qui se
comporte comme celui de Snowsky.

**Après ce tag**, le firmware s'en éloigne délibérément : nouvelles fonctions, interface
et comportements propres. Le tableau « État » décrit l'époque fidèle ; les changements
qui suivent sont notés dans « Au-delà de l'origine », plus bas.

## État

Chaque ligne « fait » a été comparée au firmware d'origine dans l'émulateur. Les textes de
`firmware/src/stock/text/menus.txt` donnent la liste complète des fonctions à couvrir.

| Domaine | État |
|---|---|
| Démarrage, écran, touches, extinction | fait ; au lieu du chargement de l'origine, un journal façon noyau Linux (`ui/screens/boot.rs`) écrit au fil des étapes, sans attente : l'accueil arrive à 0,16 s dans l'émulateur |
| Accueil, explorateur, carte SD, sous-dossiers, noms longs Unicode | fait |
| Images, police et textes d'origine, 21 langues | fait |
| MP3, FLAC, AAC, OGG, WMA, WAV via les décodeurs d'origine | fait, testé sur de vraies pistes MP3 et FLAC, puis AAC, WMA et WAV 24 bits/192 kHz générés, en temps réel dans le navigateur |
| APE, DFF, DSF | branchés, sans fichier de test |
| Fréquences 44,1, 48, 88,2, 96, 176,4 et 192 kHz, réglages relevés sur l'origine | fait, débit réel mesuré en WAV ; sous 44,1 kHz refusé |
| Répétition, aléatoire, morceau suivant et précédent, onglet Lecture | fait |
| Lecture en arrière-plan pendant les menus | fait, comme l'origine |
| Son indépendant de l'écran : blocs DMA enchaînés sous interruption, cœur 0 endormi quand rien ne presse | fait, confirmé à l'oreille sous Firefox |
| Filtre, gain : appliqués et enregistrés à la validation, en pleine lecture | fait, écritures DAC identiques à l'origine |
| Égaliseur, 6 préréglages, aperçu en direct au curseur, Retour annule | fait, moins de 0,5 dB d'écart sauf aux extrêmes du spectre |
| Égaliseur personnalisé : 5 bandes de ±10 dB, Menu change de bande, OK enregistre, Retour annule, son en direct | fait, écrans identiques au pixel près, réponse à 0,2 dB de l'origine. Après Retour, l'origine garde l'aperçu dans le son : nous revenons au réglage enregistré |
| Fichier illisible : « Format non pris en charge » 1 s sur l'écran assombri, puis le morceau lisible suivant, dans le sens du déplacement | fait, comparé à l'origine depuis la liste et par morceau précédent |
| Fenêtres sur l'écran assombri : lumière / 2 sous une question, / 8 sous un message ; coins transparents des boîtes | fait, fond identique au pixel près |
| Menu de l'explorateur : chez l'origine, ajouter aux favoris ou supprimer le fichier ; ici, Menu remonte comme Retour partout, comme l'origine sur un dossier | retirés à la demande de l'utilisateur. Choix voulu |
| Favoris (rubrique, menus, appui long sur Menu, cœur de l'écran de lecture) | retirés à la demande de l'utilisateur. Choix voulu |
| Menu dans les listes de morceaux de la médiathèque : sans effet, l'origine n'y propose que les favoris | fait |
| Rubrique vide : « Aucun fichier audio trouvé » 2 s | fait, mesuré sur l'origine |
| Dossier vide dans l'explorateur : panneau vide, sans message | fait, identique au pixel près |
| Retour à l'accueil : onglet Musique après l'explorateur, la médiathèque ou la lecture ; les réglages retrouvent leur onglet | fait |
| Icônes des menus de réglages : version de la ligne non choisie, icônes écran, thème, restauration | fait, identiques au pixel près |
| Paroles absentes : aucun message, comme l'origine | vérifié |
| Bluetooth : titre « Connexion en cours », puis « Connexion établie » 1 s, puis appareils appairés ; Retour ramène au sous-menu | fait, comparé à l'origine |
| Bluetooth : l'origine affiche 100 dans la barre d'état après la connexion, tant que rien ne joue, puis le vrai volume dès la lecture ; nous montrons toujours le vrai volume | compris : affichage transitoire de l'origine, écart voulu |
| Bluetooth : niveau 0 annoncé au casque à la connexion quand rien ne joue, volume au démarrage ; DAC laissés allumés et réglés comme sur l'origine ; Retour après une connexion ramène au menu système | fait, trames et écrans comparés à l'origine |
| Messages de mise à jour du firmware : viennent du chargeur au démarrage, que l'émulateur ne fait pas tourner | invérifiable dans l'émulateur |
| Listes `.m3u` : ouvertes sur leurs titres, « Aléatoire » en tête, dans la médiathèque comme dans l'explorateur. Choix voulu : l'origine les lance directement | fait |
| Listes de la médiathèque : titre des tags au lieu du nom de fichier, tri sans tenir compte de la casse. Choix voulu | fait |
| RAM : file de lecture serrée (8 octets par morceau), liste M3U dans la mémoire du dossier ouvert, dossier à 24 octets par élément (2048 au plus, début de nom sur un octet par caractère) ; environ 54 Ko libres sur 288 Ko | fait |
| Balance : appliquée en direct, ±12, panneau d'origine | fait, écritures DAC et pixels identiques à l'origine |
| Écran de lecture : compteur, filtre, répétition, égaliseur, tags, format, badges, bobines, temps | fait, identique au pixel près sauf ce qui défile ; 8 formats comparés |
| Tags ID3, Vorbis, MP4, ASF, RIFF, APE | fait pour ceux testés ; APE et DSF sans fichier |
| Écran de volume, modes de touches A/B/C, double clic, appui long, avance rapide | fait ; mode C comparé à l'origine : l'appui long change de morceau une fois |
| Touches des listes et menus : action au relâchement, rien au relâchement d'un appui long (> 0,5 s), plus et moins répétés toutes les 100 ms, Retour maintenu ramène à l'accueil sur l'onglet Musique, y compris depuis l'accueil (avant, l'accueil tournait alors à vide et ignorait les touches) | fait, mesuré sur l'origine en temps émulé |
| Bouton marche : clic éteint l'écran, appui long éteint | fait |
| Listes par pages, texte défilant, tri, jusqu'à 2048 éléments par dossier | fait |
| Pochette : disposition d'origine, JPEG baseline 4:2:0 de MP3 et FLAC, comme l'origine | fait ; réduction de l'image différente, méthode d'origine non identifiée |
| Pochette : aussi le 4:4:4, le 4:2:2 et le gris, que l'origine refuse. Choix voulu | fait ; le JPEG progressif garde le disque |
| FLAC au-delà de 48 kHz : le décodeur échoue dans l'émulateur, chez l'origine comme chez nous | à comprendre, sans doute l'émulateur |
| Médiathèque : mise à jour, toutes les pistes, artistes, albums, genres | fait, testé sur 940 vrais morceaux |
| Médiathèque : rubrique Fichiers, message si vide, icône de carte, conservation après rechargement | fait |
| Listes `.m3u` ouvertes depuis l'explorateur | fait, comme l'origine |
| Rubrique M3U de la médiathèque : les listes trouvées sur les deux supports. Choix voulu : l'origine la laisse vide | fait, triées par nom |
| Médiathèque : mémoire interne et carte ensemble. Choix voulu, différent de l'origine | fait |
| Reprise du morceau, de la position et de sa liste d'origine (dossier, album, M3U) | fait ; reprise depuis une liste M3U vérifiée, dans l'ordre de la liste |
| Paroles `.lrc` : à la place du titre, ou panneau à trois lignes avec pochette | fait, identique au pixel près |
| Thèmes : images, couleurs, application immédiate | fait, 5 thèmes comparés à l'origine |
| Délai d'écran, luminosité en direct, économie d'énergie, minuterie d'arrêt | fait, durées et registres relevés sur l'origine |
| Horloge à volets, réglage de la date, économiseur | fait, heure gardée par l'horloge temps réel ; l'économiseur ne s'ouvre que depuis l'accueil et l'écran de lecture |
| Sous-menus ouverts dans le panneau droit, comme l'origine | fait |
| Filtre numérique des DAC : écrit comme l'origine, mais non simulé par l'émulateur, donc inaudible | à décider |
| Limite de volume | fait, identique au pixel près |
| Restauration des réglages | fait |
| Formatage de la mémoire interne et de la carte | retiré à la demande de l'utilisateur. Choix voulu. Vérifié avant retrait : nos fichiers étaient bien effacés ; dans l'émulateur, ceux de l'origine restaient visibles |
| Lecture de l'ALAC (`.m4a` en Apple Lossless, `.alac`) | retirée à la demande de l'utilisateur, format peu utilisé : en 24 bits/96 kHz il demande plus que nos 96 MHz. Un tel fichier est refusé comme illisible ; l'AAC en `.m4a` reste lu |
| Option « passer au dossier suivant » | fait, testé sur deux dossiers |
| Niveau réel de batterie, icônes, message et extinction batterie faible | fait, seuils de l'origine |
| Détection du jack | non identifiée : aucune réaction observable de l'origine dans l'émulateur |
| Niveau Bluetooth : volume normal en lecture, 0 en pause. Pas de volume séparé à l'origine | fait |
| Bluetooth : recherche, connexion, reconnexion au démarrage, son vers le casque, boutons du casque | fait dans l'émulateur, module simulé |
| Médiathèque à jour toute seule au démarrage et au changement de carte. Choix voulu | fait |
| Mise à jour par `.IMG` à la racine de la mémoire interne | fait dans l'émulateur, à la place du chargeur |
| USB : détection du câble, charge, choix du mode | fait |
| USB Copie dans l'émulateur : la page remplace la mémoire interne, le lecteur la relit au débranchement | fait, simulé |
| USB stockage et USB DAC réels : pilote du contrôleur USB | à faire, invérifiable dans l'émulateur qui ne simule pas ce contrôleur |
| Modèle 512 Mo : puce détectée, image `MINIRUST.IMG` | fait dans l'émulateur |
| Animation des bobines de volume, barre d'actualisation | fait |
| Initialisation des DAC : broches GPIO2.0-2 dans l'ordre de l'origine (GPIO2.0 retombe après la table), table I2C identique, échantillons identiques bit pour bit à l'origine | fait ; l'écart de 0,7 dB d'une ancienne mesure n'existe plus. Non reproduit : l'impulsion de GPIO2.0-1 au démarrage du lecteur, et le volume 0x5C écrit brièvement avant le bon |
| Émulateur : interpréteur à 25-40 ns par instruction ; un cache d'instructions décodées donnerait plus de marge | facultatif, plus de coupures sous Firefox |
| Décodeurs réécrits en Rust | FLAC écrit, identique à ffmpeg, pas encore branché |

## Au-delà de l'origine

Ce qui change après le tag `parite-origine`, volontairement différent du firmware d'origine.
Fait : plus aucun contenu du firmware d'origine dans l'image (décodeurs, images, polices,
textes) ; elle peut être redistribuée.

| Domaine | Changement | État |
|---|---|---|
| Formats | MP3, FLAC et WAV seulement, tous par notre programme du cœur 1 (sauf le WAV 16 bits stéréo, lu par le cœur 0). AAC, OGG, WMA, APE, DFF et DSF retirés avec les décodeurs d'origine : leurs fichiers n'apparaissent plus. Tags MP4, ASF, APE et DSF retirés avec eux | fait ; 139 captures identiques à `parite-origine` dans l'émulateur ; WAV 24 bits et mono vérifiés au son. À essayer sur le vrai lecteur : WAV 24 bits et mono, qui passaient par le décodeur d'origine |
| Images | dessinées par le code (`src/resources/drawings.rs`) : fonds unis, rectangles arrondis, icônes monochromes, aux tailles des images d'origine. Un seul thème, sombre ; l'entrée « Thème » est retirée. Bobines fixes. Légendes des modes de touches laissées vides. La construction n'a plus besoin du firmware officiel | fait ; tous les parcours revus dans l'émulateur. Menus : -42 % de travail du cœur 0, plus aucune lecture de la mémoire pour l'affichage. Base provisoire, avant la refonte de l'interface |
| Polices | Fusion Pixel Font 12 px (interface, secours GNU Unifont) et 10 px (petite police, secours 8 px), licence OFL, dans `firmware/fonts/`. Chinois et japonais couverts. Un peu plus étroites : les libellés coupés en montrent davantage | fait ; tous les écrans revus dans l'émulateur |
| Textes | français et anglais, écrits dans `src/resources/texts.rs` avec nos mots ; les 19 autres langues retirées. Un réglage enregistré en anglais le reste, toute autre langue passe en français. Écran « Formats audio » limité à FLAC, WAV et MP3 | fait ; menus revus dans l'émulateur |

## Performance comparée à l'origine

Mesurée par `tools/perfdiff.py` (temps émulé égal, mêmes actions). Travail des deux cœurs, en
millions de cycles par seconde :

| Action | Origine | Ce firmware |
|---|---|---|
| Démarrage | 120 | 1,5 |
| Accueil, écran allumé | 96 (jamais endormie) | ~0 |
| Lecture MP3, écran allumé | 242, à 232 MHz | 21, à 96 MHz |
| Lecture MP3, écran éteint | 13,3, à 232 MHz | 13,8, à 96 MHz |
| Menus | 232 | 1,7 |

Écran éteint, l'essentiel est le décodeur d'origine sur le cœur 1, identique des deux côtés.
Corrigé pour en arriver là : l'écran de lecture ne dessine plus écran éteint, et l'attente
avant chaque `DECODE` se compte en temps (le cœur 0 dort) au lieu de passages de boucle.
Reste à mesurer : un égaliseur actif (5 filtres par voie, en logiciel sur le cœur 0).

## Écarts connus, laissés en attente de l'usage

- « Précédent » revient au début du morceau après 3 s de lecture, comme l'origine (seuil relevé
  dans son code, overlay 33), sinon passe au morceau d'avant.

Tests de lecture écran éteint et des boutons avec un casque Bluetooth : `tools/screen_off_test.py`
et `tools/bt_buttons_test.py` (morceaux de notes pures, vérifiés au son produit).

## Avant tout essai sur un vrai lecteur

Rien de ceci n'a tourné sur du vrai matériel : l'émulateur n'exige aucune de ces séquences.

Fait, d'après le journal du firmware d'origine :

- broches, horloges et PLL du système (`sdk/src/board.rs`, 177 étapes dans le même ordre) ;
- contrôleur de stockage : FIFO, horloge carte, attentes (`sdk/src/mmc.rs`) ;
- alimentation des DAC, I2C0, 72 réglages DAC, PLL audio et I2S ;
- format de l'image : 32 Mio, date de build, CRC Rockchip ;
- accès mémoire : un parcours de lecture (8 Go et 512 Mo) ne touche aucune adresse hors de la
  RAM et des blocs utilisés par l'origine (commande `unknown` de l'émulateur), et la RAM utilisée
  reste sous celle de l'origine ;
- aucune attente sans fin : UART, Bluetooth, I2S et `delay_us` abandonnent si le matériel ne
  répond pas, au lieu de figer le lecteur ;
- chien de garde : coupé et tenu en reset dès le démarrage, comme l'origine ;
- horloges, resets et fonctions de broches : comparés à l'origine (`tools/hwdiff.py`) au repos
  et en lecture. Ajoutés : bus de l'écran, broche et horloge du rétroéclairage, horloge des
  touches, horloges de l'I2S, de la RAM et des accélérateurs du cœur 1, GPIO1.4. L'émulateur
  signale désormais ces oublis (commande `warnings`) ; seuls subsistent le chien de garde, les
  broches I2C laissées en I2C au repos et les réglages liés aux 232 MHz de l'origine.

Encore inconnu ou manquant :

- horloge temps réel sur I2C1 : lue et réglée dans l'émulateur, mise en route de l'I2C1 jamais
  essayée sur le vrai lecteur (sans réponse, le firmware garde l'heure enregistrée) ;
- UART de debug : l'origine le configure, pas le SDK ; les messages peuvent ne pas sortir ;
- lecture de l'identifiant de l'écran (l'origine la fait à la main sur GPIO0.12 et 0.16–23,
  nous la sautons) : d'autres dalles demanderaient une autre initialisation ;
- rôle de GPIO1.4, GPIO2.9 et du reset `CRU 0xC0` bit 13, reproduits sans être compris ;
- montée en fréquence pendant la lecture : l'origine choisit une fréquence par format au
  lancement du morceau et la garde, pause comprise (WAV 44,1 kHz : 205 MHz, FLAC 48 kHz :
  224 MHz, MP3 48 kHz : 232 MHz). Nous restons à 96 MHz : MP3 et FLAC 48 kHz y occupent le
  cœur 1 à 12–13 %, le WAV le cœur 0 à 4 %, AAC et WMA le cœur 1 à 19–24 %. L'ALAC
  24 bits/96 kHz ne tenait pas (format retiré depuis) : il lui faut environ 114 M cycles/s sur le cœur 1 (l'origine,
  à 205 MHz, l'y occupe à 56 %), soit plus que nos 96 MHz ; 156 coupures en 12 s. Le WAV
  24/192 passe avec 10 ms de réserve seulement (l'anneau ne tient que 85 ms à 192 kHz). Si un
  format lourd venait à manquer de puissance : monter la fréquence selon la charge du cœur 1. Coupures et réserve minimale sont comptées par
  `engine/playback/health.rs` et affichées dans « Informations produit » ;
- délais du reset des DAC : relevés sur l'origine (0,6 à 5,4 ms), nous prenons 10 ms par prudence ;
- horloge rapide de la carte SD, déduite de celle de l'eMMC ;
- en-tête de l'image : nos images n'étaient pas lancées par le vrai lecteur (écran noir, ni
  rétroéclairage ni USB). Cause trouvée le 17/11/2026 par sondes (`diag/blink`) : l'origine
  garde une copie de l'en-tête à l'offset écrit en `0x1F4`, que la puce exige. Corrigé dans
  `tools/pack_firmware.py`, et l'émulateur refuse désormais une image sans cette copie ;
- zone utilisée pour nos données (`0x2F000`, `0x30000`, `0x41000`) : à vérifier sur un vrai lecteur.

Essais sur le vrai lecteur 512 Mo, 16 et 17/11/2026 : le firmware de diagnostic démarre et
s'affiche, après trois corrections trouvées par sondes clignotantes (`diag/blink`,
`diag/MINIETAPES.IMG`) : copie de l'en-tête à l'offset de `0x1F4`, reprise des mains du
chargeur (`sdk/src/startup.rs`), retour au quartz avant de reprogrammer la PLL (`board.rs`).
Mesuré : SRAM système de 640 Ko (l'émulateur est passé de 1 Mo à 640 Ko ; l'origine et notre
firmware restent sous `0x03082000`). La RAM du cœur 1 lisait 0 Ko faute d'horloge : le
diagnostic l'alimente désormais : 384 Ko confirmés. Cœur Cortex-M3 r2p0. Écran : des pixels
se perdaient tant que le tampon d'écriture du cœur restait actif ; `display::init` le coupe,
et les 9 lignes du diagnostic s'affichent entières. Fréquence réelle encore non mesurée
(SysTick n'a pas de référence utilisable).

Notre firmware complet démarre ensuite sur le vrai 512 Mo et l'interface répond, après :
lecture de la SD NAND adressée en octets (SDSC), bus de 4 bits et horloge de l'origine
(4,3 Mo/s), disposition lue dans l'IDB (zone système de 68 Mo, volume de 207 Mo trouvé), et
nos données déplacées après l'index de l'origine (`SAVE + 0x58000`), là où elles ne touchent
ni aux firmwares ni au volume. La console de démarrage détaille le stockage et reste affichée
en cas d'anomalie. Restent à essayer sur le vrai lecteur : lecture d'un morceau (DAC, I2S,
cœur 1), carte microSD, Bluetooth ; l'USB n'est pas écrit.

Premier essai proposé : le firmware de diagnostic `diag/` (`MINIDIAG.IMG`). Il n'utilise
que la mise en route, l'écran et les boutons, et affiche le processeur, sa fréquence mesurée
et la taille de la RAM. Voir `diag/README.md`.

Essai : uniquement par écriture directe en MaskRom avec `tools/flash_maskrom.sh`, jamais en déposant
le fichier en mémoire, ce qui a déjà causé une boucle de mise à jour sur un firmware modifié.
