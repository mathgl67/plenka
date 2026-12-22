# Exporter les positifs

## Dans l'interface

Cliquez sur **Exporter les positifs**, ou appuyez sur
<kbd>Ctrl</kbd>+<kbd>E</kbd>. Les fichiers vont dans le dossier du rouleau :
`tiff/` par défaut. Pour choisir ce qui est écrit, ouvrez l'onglet
**Export** et cochez une ou plusieurs recettes.

![L'onglet Export](images/export.webp)
*L'onglet Export, une planche contact demandée.*

Si les dossiers contiennent déjà un export précédent, plenka demande avant
de les vider : voir [L'onglet Export](export.md).

## En ligne de commande

```sh
plenka convert 2026-014/                                  # les recettes du rouleau
plenka convert 2026-014/ --export jpeg                    # celle-ci
plenka convert 2026-014/ -o ailleurs/ --format jpeg --resize 2048
```

## Recettes

Les recettes sont les vôtres, pas celles du rouleau : tous les rouleaux
peuvent s'en servir. plenka en fournit trois, `tiff` (16 bits, pleine
taille, exportée par défaut), `jpeg` et `dng`. **Recettes…** ouvre une
fenêtre où on les ajoute, les duplique, les supprime et les règle :

![Les recettes d'export](images/recipes.webp)
*La fenêtre des recettes.*

| Champ | |
|---|---|
| **Recette** | son nom, celui que cochent les rouleaux |
| **Dossier** | le dossier où elle écrit, dans celui du rouleau (son nom par défaut) |
| **Format** | TIFF, JPEG ou DNG (voir [Formats de sortie](output-formats.md)) |
| **Réduire à** | les positifs réduits à ce grand côté (pas pour le DNG) |
| **Espace couleur** | sRGB, Adobe RGB ou ProPhoto, pour les positifs couleur (pas pour le DNG) |
| **Qualité** | la qualité JPEG |
| **Bits** | 8 ou 16, pour le TIFF |
| **Compression** | sans perte (cochée par défaut) ou aucune, pour le TIFF et le DNG (voir [Compression](output-formats.md#compression)) |
| **Noms de fichiers** | des noms à elle, comme le **Nom** du rouleau ; vide, ceux du rouleau |
| **Exportée par défaut** | par les rouleaux qui n'en cochent aucune |

Une vue est rendue une fois par espace couleur qu'utilisent ses recettes,
puis chaque recette en écrit son fichier. Changer une recette change ce
qu'écrira le prochain export de chaque rouleau qui s'en sert.

Les recettes sont enregistrées, dès qu'on les change, dans
[`recipes.toml`](recipes-file.md), qui peut aussi s'écrire à la main.

## Noms

Les positifs sont nommés d'après le **Numéro** du rouleau (dans les
[informations](information.md)) et celui de la vue : un rouleau numéroté
`2026-06` donne `2026-06-01.jpg`, `2026-06-02.jpg`… Sans numéro, le nom du
dossier du rouleau le remplace. Le nom peut contenir :

| Champ | |
|---|---|
| `{number}` | le numéro du rouleau, sinon le nom de son dossier |
| `{frame}` | le numéro de la vue, sur deux chiffres : `01`, `02`… |
| `{roll}` | le nom du dossier du rouleau |
| `{scan}` | le nom du fichier du scan, sans `.tiff` |

`{frame}` (ou `{scan}`) doit y être, pour que chaque vue ait son propre
fichier. La section montre les premiers noms, ou pourquoi un nom ne
convient pas. C'est la clé `name` de `plenka.toml`, et `--name` de
`plenka convert` et `plenka scan-frames --convert`. Une recette qui a ses
propres noms les utilise à la place.

Avec `plenka convert`, les positifs exportés avant sous d'autres noms
restent tels quels : le rapport le signale, et on peut les retirer à la
main.

## Pour un autre logiciel

- **Lightroom, darktable, RawTherapee** : la recette `dng`. Le fichier porte
  le positif avant la courbe de ton, avec toute sa latitude : voir
  [DNG](output-formats.md#dng).
- **Un logiciel de retouche** : le TIFF 16 bits, en Adobe RGB ou ProPhoto si
  vous comptez pousser les couleurs.
- **Le web** : le JPEG en sRGB, réduit à 1920 pixels environ.
