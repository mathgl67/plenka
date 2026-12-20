# Exporter

**Exporter les positifs** écrit les positifs dans le dossier du rouleau,
comme le ferait [`plenka convert`](converting.md), avec les informations
du rouleau écrites dans chacun. Ce qui est écrit vient de **recettes** :
chaque recette est un format, une taille et un espace couleur, et écrit
dans son propre dossier du rouleau. Un rouleau peut être exporté par
plusieurs à la fois : des TIFF pleine taille dans `tiff/` et des JPEG de
1920 pixels dans `jpeg-1920/`, par exemple.

L'onglet **Export** du panneau latéral règle l'export du rouleau ; il est
enregistré dans `plenka.toml` avec les autres réglages. Ses sections :
**Positifs** (les noms et les recettes), **Planche contact**, et
**Fichiers** (où ils vont), puis le bouton de l'export.
<kbd>Ctrl</kbd>+<kbd>E</kbd> exporte aussi.

![L'onglet Export](images/20-fr-export.png)
*L'onglet Export, une planche contact demandée.*

| Réglage | |
|---|---|
| **Nom** | le nom des positifs, `{number}-{frame}` par défaut : voir [Noms](#noms) |
| **Recettes** | une case par recette : celles cochées exportent le rouleau (la clé `export` de `plenka.toml`) ; aucune cochée, les recettes exportées par défaut |
| **Recettes…** | la fenêtre des recettes : voir [Recettes](#recettes) |
| **Faire une planche contact** | aussi `<numéro>-contact.pdf` à la racine du rouleau, avec les vues par bande (**Par bande**), le sens des bandes (**Bandes**) et celui de la page (**Page**) |

**Fichiers** montre où vont les fichiers : le premier fichier de chaque
recette et la planche contact. Après un export, le rapport liste les
fichiers et les vues poussiéreuses, et une version des réglages est gardée
dans l'[historique](information.md#historique).

Quand le dossier d'une recette contient déjà des fichiers (un export
précédent), **Exporter les positifs** demande d'abord : **Vider et
exporter** vide ces dossiers, puis écrit les positifs, si bien qu'aucun
fichier de l'export précédent ne reste parmi les nouveaux (une vue retirée
depuis, un ancien nom) ; **Annuler** laisse tout tel quel. Un dossier qui
contient les scans du rouleau ou son `plenka.toml` n'est jamais vidé :
l'export s'arrête et le rapport dit pourquoi.

## Recettes

Les recettes sont les vôtres, pas celles du rouleau : tous les rouleaux
peuvent s'en servir. plenka en fournit trois, `tiff` (16 bits, pleine
taille, exportée par défaut), `jpeg` et `dng`. **Recettes…** ouvre une
fenêtre où on les ajoute, les duplique, les supprime et les règle :

![Les recettes d'export](images/14-fr-recipes.png)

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

Les recettes sont enregistrées, dès qu'on les change, dans `recipes.toml`
dans le dossier de configuration de plenka (`~/.config/plenka/` sous Linux,
`~/Library/Application Support/plenka/` sous macOS, `%APPDATA%\plenka\`
sous Windows) ; `plenka recipes` montre où, et les liste. Le fichier peut
s'écrire à la main :

```toml
default = ["tiff"]

[tiff]
format = "tiff"

[web]
folder = "jpeg-1920"
format = "jpeg"
size = 1920
quality = 90

[tirages]
format = "tiff"
bits = 16
color-space = "adobe-rgb"
name = "{number}-{frame}-tirage"
```

Chaque table est une recette, de son nom. Ses clés : `folder` (le nom de
la recette s'il n'est pas donné), `format` (`tiff`, `jpeg`, `dng`), `size`
(pixels, grand côté), `quality` (92), `bits` (16), `color-space` (`srgb`,
`adobe-rgb`, `prophoto`), `compression` (`lossless`, `none`) et `name`. `default` liste les recettes exportées
par défaut. Une fois le fichier là, il porte toutes les recettes : celles
que fournit plenka ne servent que sans lui.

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
