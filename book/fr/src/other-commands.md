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

## import : des images déjà scannées

```sh
plenka import labo/*.jpg -o 2026-016/ --film slide --frame-size 135
```

Apporte dans une pellicule des JPEG ou des TIFF faits par un labo ou un autre
logiciel. Chacun devient un scan (`NN.tiff`, 16 bits), numéroté après ceux qui y
sont, dans l'ordre des noms de fichiers. Les originaux sont seulement lus. La
pellicule s'ouvre, se règle et s'exporte ensuite comme une autre. Scanner le film
avec plenka donne plus de matière : un JPEG a perdu une partie de ses ombres et de
ses hautes lumières.

- `--film slide` : des positifs, diapositives ou scans de négatifs par un labo. Ils
  sont montrés tels quels tant que vous ne changez pas de réglage. Les négatifs ne
  peuvent pas encore être importés.
- `--frame-size 135` : le format du film, d'où la résolution est calculée ; ou
  `--resolution 2400`, si vous la connaissez. Les fichiers disent rarement celle du
  film.
- `--profile srgb|linear` : comment lire les valeurs, quoi que dise le fichier. Par
  défaut, son profil de couleur est suivi ; sans profil, un JPEG ou 8 bits sont lus
  en sRGB, et pour 16 bits la commande demande de choisir.
- `--dry-run` : dit ce qui serait importé, et n'écrit rien.
- `--again` : importe de nouveau les images que la pellicule a déjà.

Les couleurs sont ramenées à sRGB : les plus vives d'une image en Adobe RGB ou en
Display P3 sont perdues, et le compte rendu le dit. Une pellicule est toute grise ou
toute en couleur : avec des images en couleur, les grises passent en couleur. Des
positifs ne vont pas dans une pellicule de négatifs. Gardez les originaux hors du
dossier de la pellicule, ou dans un sous-dossier à eux. Un JPEG CMJN, un TIFF
« big-endian » et un TIFF à quatre canaux sont refusés.

## renumber : les numéros des vues

```sh
plenka renumber 2026-014/ --reverse
```

Donne aux vues d'un rouleau les numéros qu'elles ont sur le négatif, comme
[**Renuméroter…**](light-table.md#renuméroter-les-vues) : les scans sont
renommés, et ce que `plenka.toml` et `roll.toml` disent de chaque vue suit.

- `--reverse` : la dernière d'abord.
- `--reverse-strips` : la dernière d'abord dans chaque bande de film, selon la
  place dans le porte-film que disent les scans.
- `--first N` : dans le même ordre, à partir de N.
- `--map ANCIEN=NOUVEAU,…` : vue par vue (`1=36,2=35`).
- `--frames 1-6,9` : ces vues seulement (pas avec `--map`).
- `--dry-run` : dit ce qui changerait, et ne change rien.

La même commande avec `--reverse` ou `--reverse-strips` à nouveau remet tout.
Deux vues n'ont jamais le même numéro, et aucun fichier n'est écrasé : c'est
refusé avant que rien ne bouge. Interrompue (une coupure de courant), elle est
terminée quand le rouleau est ouvert, converti ou renuméroté ensuite. Pas sur un
rouleau ouvert dans l'interface, qui ne la suivrait pas : servez-vous-y de
**Renuméroter…**.

## protect, verify, repair : les scans bruts gardés intacts

`plenka protect 2026-014/` écrit une parité à côté des scans bruts d'un rouleau,
`plenka verify 2026-014/` les vérifie avec elle, `plenka repair
2026-014/` refait ceux qui sont abîmés : voir
[Protéger les scans bruts](protecting.md).

## frames : détection sur un aperçu

```sh
plenka frames apercu.tiff --film color --frame-size 135 --annotate trouvees.tiff
```

Lance la détection des vues sur un aperçu du porte-film et affiche les
vues ; `--annotate` les dessine sur une copie. `--margin` et `--min-frame` sont
ceux de [`scan-frames`](scanning.md#options).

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
[signatures](signatures.md#signatures-et-filigranes), et les liste : nom,
texte ou image.

## borders : les bordures

```sh
plenka borders
```

Montre où est votre fichier de [bordures](signatures.md#bordures), et les
liste : nom, et les valeurs que prendrait `--border`.

## presets : les préréglages

```sh
plenka presets
```

Montre où est votre fichier de [préréglages](presets.md), et les liste : nom,
et réglages.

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
