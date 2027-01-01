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

`plenka import labo/*.jpg -o 2026-016/ --film slide --frame-size 135` apporte dans un
rouleau les images d'un labo ou d'un autre logiciel : voir [Importer des images déjà
scannées](importing.md#en-ligne-de-commande).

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

La même commande avec `--reverse` ou `--reverse-strips` à nouveau remet tout
en place.
Deux vues n'ont jamais le même numéro, et aucun fichier n'est écrasé : c'est
refusé avant que rien ne bouge. Interrompue (une coupure de courant), elle est
terminée quand le rouleau est ouvert, converti ou renuméroté ensuite. Ne l'utilisez
pas sur un rouleau ouvert dans l'interface, qui ne la suivrait pas : passez alors
par **Renuméroter…**.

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
| `plenka list` | les scanners branchés, avec ce que prend `-d` (et, sous Windows, leur pilote) |
| `plenka models` | les modèles que plenka connaît |
| `plenka info` | interroge le scanner : identité, capacités, état |
| `plenka eject` | rend le porte-film qu'un OpticFilm 135 ou 135i, ou un FS4000US, a entraîné |

`-d VID:PID` (`--device`) choisit un scanner quand plusieurs sont branchés (`info`, `eject`,
`scan`, `scan-frames`, `dev`). Deux du même modèle se distinguent par leur port USB, comme
`plenka list` le montre : `-d 04b8:0151@1.4`. Il change quand le scanner est branché ailleurs.
Sans `-d`, plenka prend le premier qu'il connaît (un V600 en dernier), et nomme les autres.

## Pour les développeurs

`plenka dev` regroupe les outils du protocole : `dev scan`, `dev focus`,
`dev sharpness`, `dev probe` et `dev raw` ; `dev v600`, pour le
[Perfection V600](scanners.md#le-perfection-v600) et son micrologiciel, et `dev camera`,
pour un appareil photo en USB : avec `--record`, il note ce qui passe par le câble, pour
[faire prendre en charge un appareil](new-camera.md). `dev perf [chemins…]` résume
les statistiques de temps (fichiers ou dossiers de `*.jsonl` ; sans chemin,
le dossier de l'interface), chaque chemin à part, pour comparer deux
exécutions.

| Variable | |
|---|---|
| `PLENKA_TRACE=1` | afficher chaque échange USB, et le temps de chaque étape |
| `PLENKA_PERF=dossier` | écrire le temps de chaque étape dans ce dossier (`1` : celui de l'interface), pour `dev perf` |
| `PLENKA_ICE_MASK=masque.tiff` | `convert` écrit le masque de défauts infrarouge trouvé (blanc = réparé), pour vérifier le nettoyage |
