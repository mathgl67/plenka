# Numériser : scan-frames

`plenka scan-frames` fait l'aperçu du porte-film, trouve les vues et
numérise chacune ; avec `--convert`, il fait aussi les positifs.

```sh
# Négatifs couleur, avec nettoyage infrarouge, convertis à la fin
plenka scan-frames --film color --ice --convert -o rouleau1/

# Négatifs N&B, avec retrait des poussières
plenka scan-frames --film bw --convert --dust -o rouleau2/

# Diapositives
plenka scan-frames --film slide --ice --convert -o diapos/
```

> [!TIP]
> Commencez par `--dry-run` : aperçu et détection seulement, pour vérifier
> les vues avant de les numériser.

## Un rouleau en plusieurs lots

Un rouleau plus long que le porte-film se fait en plusieurs lots : chargez
les bandes suivantes et relancez la même commande. Les vues sont
numérotées à la suite de celles déjà numérisées (`--first N` fixe le
numéro, rarement utile), et un scan n'est jamais écrasé. `--convert` sur
le dernier lot convertit tout le rouleau d'un coup. Ne convertissez qu'à la
fin, pour que le rouleau soit analysé ensemble et que sa planche contact
porte toutes les bandes :

```sh
plenka scan-frames --film color --ice -o 2026-014/     # bandes 1-3 : vues 1-18
plenka scan-frames --film color --ice -o 2026-014/     # bandes 4-6 : vues 19-36
plenka scan-frames --film color --ice -o 2026-014/ --convert --contact-sheet
```

## Fichiers écrits

`-o` est un dossier (finissant par `/`, ou existant) qui contient le
rouleau : `-o 2026-014/` écrit `2026-014/01.tiff`, `02.tiff`… Le dossier
est le rouleau : son nom n'est pas répété dans celui des scans. Mettez-y
aussi le `roll.toml` du rouleau. `-o` peut aussi être un préfixe,
`-o rouleau1` écrivant `rouleau1-01.tiff`… ; un dossier dont les scans ont
un préfixe continue avec lui.

| Fichier | Contenu |
|---|---|
| `preview.tiff`, `preview-frames.tiff` | l'aperçu, et les vues trouvées dessinées dessus (`preview-NN` pour un lot commençant à la vue NN) |
| `NN.tiff` | chaque vue, linéaire 16 bits : le scan brut à garder |
| `NN-ir.tiff` | sa passe infrarouge (`--ice`) |
| `tiff/<numéro>-NN.tiff` | le positif (`--convert`), dans le dossier de chaque [recette](export.md#recettes) (`--export`, sinon celles par défaut) ; nommé comme à l'[export](export.md#noms) |

## Options

| Option | Défaut | |
|---|---|---|
| `--film bw\|color\|slide` | bw | le film : les négatifs ont des intervalles clairs entre les vues, les diapositives sombres. Les négatifs couleur sont exposés par canal pour le masque orange |
| `-r`, `--resolution` | 2400 | dpi des vues. Vers 2400 dpi, une vue 645 prend environ 2 min 20 s avec l'infrarouge |
| `--ice` | | Digital ICE : une passe infrarouge par vue, dont la conversion se sert pour retirer poussières et rayures. Film couleur et diapositives seulement |
| `--ir-depth 8\|16` | 8 | bits de la passe infrarouge (8 comme Epson Scan, 16 comme VueScan) ; sur le V850 les deux donnent le même masque |
| `--samples N` | 1 | chaque ligne lue N fois et moyennée : le bruit du scanner divisé par √N, N fois plus lent. Le grain domine d'ordinaire, le gain est donc faible sauf dans les zones très denses |
| `--source holder\|glass` | holder | film dans les porte-films, ou posé sur la vitre (8x10 et autres plan-films) : voir plus bas |
| `--preview-resolution` | 100 | dpi de l'aperçu, multiple de 100 jusqu'à 800, pour mieux voir les vues ; elles sont toujours trouvées dessus réduit à 100 dpi |
| `--frame-size` | | le format de vue du film : voir plus bas |
| `--margin` | 1 | mm gardés autour de chaque vue ; négatif : recadre à l'intérieur (`--margin -1`) |
| `--min-frame` | 15 | vue la plus courte, en mm |
| `--mode color\|gray` | color | mode couleur |
| `--depth` | 16 | bits par canal |
| `--compression lossless\|none` | lossless | les scans compressés sans perte (Deflate), ou non : voir [Compression](output-formats.md#compression) |
| `--gamma 1.0\|1.8` | 1.0 | linéaire (ce que demande la conversion) ou gamma 1,8 pour regarder le scan tel quel |
| `--dry-run` | | aperçu et détection seulement |
| `--first N` | next | numéro de la première vue de ce lot |
| `--convert` | | faire aussi les positifs, comme un seul rouleau avec les lots précédents |
| `-d VID:PID` | | quel scanner, quand plusieurs sont branchés |

Avec `--convert`, chaque option de [convert](converting.md#options) peut
aussi être donnée.

## Format de vue

`--frame-size` donne le format du film : `135`, `half` (demi-format),
`xpan`, `645`, `6x6`, `6x7`, `6x8`, `6x9`, `6x12`, `6x17`, plan-films
`4x5`, `5x7`, `8x10`, ou `LxW` en mm (le long du film x en travers). La
détection alors :

- sépare les vues qui se touchent (une nuit sombre qui déborde sur sa
  voisine) ;
- garde les vues vides entre deux images, pour que la numérotation suive
  le film ;
- fixe la largeur en travers du film à celle du format (1 mm de plus, les
  appareils diffèrent) là où le bord du film ne se voyait pas ;
- prend un plan-film comme une seule vue.

Sans lui, une bande d'au moins trois images de même longueur (à 5 % près)
donne son propre pas, et les deux premiers points se font avec : vues
collées séparées, vues vides gardées. La liste des vues dit lesquelles ont
été séparées ou sont vides ; une vue vide est numérisée aussi, pour que
les numéros suivent le film.

Avec `--convert`, le format donne aussi au recadrage la taille de l'image
quand le rouleau a trop peu de vues pour la mesurer.

## Film sur la vitre

`--source glass` est pour un film posé sur la vitre au lieu d'un
porte-film : 8x10 et autres plan-films, ou un film qu'aucun porte-film ne
prend. Le scanner utilise alors la zone de la vitre et fait la mise au
point sur la vitre. Il n'y a pas de passe infrarouge là (le Digital ICE du
scanner ne fonctionne que dans la zone des porte-films), et aucun niveau
du noir de porte-film n'est mesuré (donnez `--black` si besoin). La
détection cherche le film comme dans un porte-film ; si elle le manque,
dessinez la vue à la main dans l'interface.

## Mise au point

Le V850 fait la mise au point pour les porte-films avec `--source holder`
(le défaut de `scan-frames`) et sur la vitre avec `--source glass`. Il n'y
a pas de mise au point manuelle : le scanner l'ignore.

## Vues poussiéreuses

Avec `--ice`, la passe infrarouge de chaque vue est mesurée juste après sa
numérisation, et une vue avec trop de défauts (`--dust-warn`) est signalée
aussitôt. À la fin, `scan-frames` liste les vues poussiéreuses avec la
commande `plenka scan` qui numérise chacune à nouveau : nettoyez la bande
(soufflette, brosse antistatique) et lancez-la. Les vues N&B sont mesurées
par `--dust` pendant la conversion.

La mesure est un repère, pas un compte : elle bouge de quelques dixièmes
de pour cent entre deux scans de la même vue, et est un peu plus haute à
basse résolution.

> [!NOTE]
> Le film N&B argentique bloque l'infrarouge : `--ice` est donc refusé
> avec `--film bw` avant même de toucher au scanner. Utilisez plutôt
> `--dust` à la conversion.
