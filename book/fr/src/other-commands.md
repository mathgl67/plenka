# Autres commandes

## scan : une zone

```sh
plenka scan --source holder --area 10,20,40,30 --film color -r 2400 --ice -o vue.tiff
```

Numérise une zone en TIFF.

- `--source flatbed|holder|glass` : tirages et documents sur la vitre (le
  défaut), film dans un porte-film, film posé sur la vitre.
- `--area gauche,haut,largeur,hauteur` en mm (par défaut : toute la
  source).
- `--film bw|color|slide`, `--mode color|gray`, `--depth`, `-r`.
- `--gamma 1.0|1.8` : 1.0 par défaut pour le film, 1.8 sur le plateau.
- `--ice` : une passe infrarouge vers `<sortie>-ir.tiff`. Il faut
  `--source holder`, `--mode color` et un film couleur ou des
  diapositives.
- `--samples N`, `--ir-depth`, `--compression lossless|none`.
- `--focus <mm>` règle la mise au point sur les scanners qui l'acceptent ;
  le V850 l'ignore et fait la mise au point selon la source.

`scan-frames` affiche cette commande pour chaque vue poussiéreuse, pour la
numériser à nouveau.

## frames : détection sur un aperçu

```sh
plenka frames apercu.tiff --film color --frame-size 135 --annotate trouvees.tiff
```

Lance la détection des vues sur un aperçu du porte-film et affiche les
vues ; `--annotate` les dessine sur une copie.

## dust : un seul positif

```sh
plenka dust positif.tiff -o propre.tiff --mask masque.tiff
```

Retire les poussières d'un positif TIFF en gris, avec les mêmes options
`--dust-*` que `convert`.

## recipes : les recettes d'export

```sh
plenka recipes
```

Montre où est votre fichier de [recettes](exporting.md#recettes), et liste
les recettes : nom, dossier, ce qu'elles écrivent, et celles exportées par
défaut.

## signatures : les signatures

```sh
plenka signatures
```

Montre où est votre fichier de
[signatures](exporting.md#signatures-et-filigranes), et les liste : nom,
texte ou image.

## borders : les bordures

```sh
plenka borders
```

Montre où est votre fichier de [bordures](exporting.md#bordures), et les
liste : nom, et les valeurs que prendrait `--border`.

## Le scanner

| Commande | |
|---|---|
| `plenka list` | les scanners branchés (et, sous Windows, leur pilote) |
| `plenka models` | les modèles que plenka connaît |
| `plenka info` | interroge le scanner : identité, capacités, état |
| `plenka eject` | rend le porte-film qu'un OpticFilm 135 ou 135i a entraîné |

`-d VID:PID` (`--device`) choisit un scanner quand plusieurs sont branchés (`info`, `eject`,
`scan`, `scan-frames`, `dev`).

## Pour les développeurs

`plenka dev` regroupe les outils du protocole : `dev scan`, `dev focus`,
`dev sharpness`, `dev probe` et `dev raw`. `dev perf [chemins…]` résume
les statistiques de temps (fichiers ou dossiers de `*.jsonl` ; sans chemin,
le dossier de l'interface), chaque chemin à part, pour comparer deux
exécutions.

| Variable | |
|---|---|
| `PLENKA_TRACE=1` | afficher chaque échange USB, et le temps de chaque étape |
| `PLENKA_PERF=dossier` | écrire le temps de chaque étape dans ce dossier (`1` : celui de l'interface), pour `dev perf` |
| `PLENKA_ICE_MASK=masque.tiff` | `convert` écrit le masque de défauts infrarouge trouvé (blanc = réparé), pour vérifier le nettoyage |
