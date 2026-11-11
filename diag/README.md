# Firmware de diagnostic

Un firmware minimal, séparé du firmware principal (`../firmware`) : il ne partage avec lui
que le SDK (`../sdk`). Il affiche ce que le vrai lecteur a dans le ventre :

| Ligne | Sens |
|---|---|
| `CPU CORTEX-M3 R2P1` | modèle et révision du cœur, lus dans `CPUID` |
| `CPUID 0X…` | le registre brut |
| `MESURE … MHZ` | fréquence réelle, comptée contre l'horloge de référence de SysTick ; `IMPOSSIBLE` si la puce n'offre pas de compteur de cycles ou de référence |
| `REGLAGE … MHZ` | fréquence que le SDK croit avoir réglée |
| `REF … MHZ` | horloge de référence déclarée par `STCALIB` ; sinon le registre brut |
| `SYSTEME … KO` | RAM trouvée à partir de `0x03000000`, test limité à 2 Mo |
| `COEUR 1 … KO` | RAM trouvée à partir de `0x01000000`, test limité à 384 Ko : au-delà commencent les registres du cœur 1 |

Après chaque taille, la raison de l'arrêt : `FAUTE` (l'adresse n'existe pas), `VIDE` (elle
ne garde pas ce qu'on y écrit), `MIROIR` (elle retombe sur le début de la zone), `LIMITE`
(tout a répondu jusqu'à la limite du test).

Le test de RAM n'efface rien : chaque mot testé reprend sa valeur. Une adresse absente lève
une faute du processeur, que le SDK rattrape (`sdk/src/probe.rs`) au lieu de figer le lecteur.

Il ne lit ni n'écrit rien sur le stockage, et dessine avec sa propre police : s'il s'affiche,
la mise en route de la carte et l'écran marchent.

## Organisation

- `src/main.rs` : mise en route, puis mesures et affichage dans l'ordre ;
- `src/probes/` : les mesures, sans dessin (`cpu.rs`, `ram.rs`) ;
- `src/screen/` : l'affichage, sans mesure (`font.rs`, `line.rs`, `report.rs`).

## Compiler

```
diag/build.sh
```

Produit `DIAGECHO.IMG` (8 Go) et `MINIDIAG.IMG` (512 Mo), identiques. Dans l'émulateur, la
fréquence n'est pas mesurable et la RAM vaut ce qu'il simule (`SYSTEME 1024 KO VIDE`,
`COEUR 1 384 KO LIMITE`) : seuls les chiffres du vrai lecteur comptent.

## Essai sur le lecteur de rechange (512 Mo)

Uniquement en MaskRom, jamais en déposant le fichier dans la mémoire du lecteur :

```
sudo tools/flash_maskrom.sh diag/MINIDIAG.IMG
```

Bouton marche maintenu 2 s : le lecteur s'éteint. Pour revenir au firmware d'origine,
relancer le script avec `MINIV400.IMG`.

Si l'écran reste noir mais s'allume (lueur du rétroéclairage), le souci vient de l'écran ;
s'il ne s'allume pas du tout, de la mise en route de la carte.
