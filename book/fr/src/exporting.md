# Exporter les positifs

## Dans l'interface

Cliquez sur **Exporter…** dans la barre du haut, ou appuyez sur
<kbd>Ctrl</kbd>+<kbd>E</kbd> : l'onglet **Export** s'ouvre. Cochez une ou
plusieurs recettes, puis cliquez sur le bouton en bas de l'onglet, ou appuyez à
nouveau sur <kbd>Ctrl</kbd>+<kbd>E</kbd>. Les fichiers vont dans le dossier du
rouleau : `tiff/` par défaut.

![L'onglet Export](images/export.webp)
*L'onglet Export, une planche contact demandée.*

Les fichiers d'un export précédent sont remplacés, les autres fichiers des
dossiers gardés : voir [L'onglet Export](export.md). Pour exporter quelques
vues, sélectionnez-les et choisissez **Sélection** dans l'onglet : voir
[Quelques vues seulement](export.md#quelques-vues-seulement).

## En ligne de commande

```sh
plenka convert 2026-014/                                  # les recettes du rouleau
plenka convert 2026-014/ --export jpeg                    # celle-ci
plenka convert 2026-014/ -o ailleurs/ --format jpeg --resize 2048
```

## Recettes

Les recettes sont les vôtres, pas celles du rouleau : tous les rouleaux
peuvent s'en servir. plenka en fournit trois, `tiff` (16 bits, pleine
taille, exportée par défaut), `jpeg` et `dng`. **Modifier…**, dessous dans
l'onglet **Export**, ouvre une fenêtre où on les règle : la liste à gauche dit ce que chacune écrit
(**Ajouter** dessous, les icônes d'une recette la dupliquent ou la
retirent) et lesquelles exportent **ce rouleau** ; au milieu, la vue
sélectionnée telle que la recette l'écrit, avec sa signature et sa bordure ; à
droite ses champs, avec en bas un exemple du fichier qu'elle écrit.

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
| **Proportions** | la largeur et la hauteur du fichier, `1:1`, `4:5`…, libres par défaut : l'image n'est jamais coupée, sa [bordure](#bordures) s'agrandit pour y arriver, ou du blanc est ajouté sans bordure (pas pour le DNG) |
| **tournées comme l'image** | les proportions suivent l'image, 3:2 devenant 2:3 autour d'une image verticale ; décochée, prises telles quelles, pour un 4:5 vertical quelle que soit l'image |
| **Noms de fichiers** | des noms à elle, comme le **Nom** du rouleau ; vide, ceux du rouleau |
| **Exportée par défaut** | par les rouleaux qui n'en cochent aucune |

Une vue est rendue une fois par espace couleur qu'utilisent ses recettes,
puis chaque recette en écrit son fichier. Changer une recette change ce
qu'écrira le prochain export de chaque rouleau qui s'en sert.

Les recettes sont enregistrées, dès qu'on les change, dans
[`recipes.toml`](recipes-file.md), qui peut aussi s'écrire à la main.

## Signatures et filigranes

Une signature est un texte ou une image (votre signature manuscrite, un
logo) posé sur les positifs quand on les exporte. Les scans, les réglages
des vues et les fichiers DNG ne changent jamais.

Les signatures sont les vôtres, pour tous vos rouleaux ; chaque rouleau
choisit la sienne, aucune par défaut.

1. Dans l'onglet **Export**, **Modifier…** à côté de **Signature** ouvre leur
   fenêtre : on en **ajoute** une, et on la voit sur une vue pendant qu'on la
   règle ; glissez-l'y vers une des neuf places.
2. Cochez-y **Utiliser pour ce rouleau**, ou choisissez-la dans la liste
   **Signature**.
3. Elle va sur tous les fichiers du rouleau, sauf les DNG, et les vues sont
   montrées avec elle, sur la table lumineuse et en grand, tant que l'onglet
   **Export** est ouvert.
4. Avec plusieurs recettes, **sur :** dit quels fichiers la prennent : le JPEG
   pour le web par exemple, et pas les tirages. C'est un choix du rouleau : les
   autres ne changent pas.

| Réglage | |
|---|---|
| **Contenu** | un texte, ou une image : un PNG, transparent autour de la signature |
| **Texte** | une ou plusieurs lignes ; **Insérer un champ** ajoute une des [informations](information.md) du rouleau, comme `© {year} {author}` |
| **Police** | Inter, ou un fichier de police à vous (`.ttf`, `.otf`) |
| **Taille** | d'une ligne, ou de l'image, en pourcentage du petit côté : le même aspect à toutes les tailles d'export |
| **Posée** | sur la photo, ou dans la bordure : [une légende](#une-légende-dans-la-bordure) |
| **Place**, marges, **Angle** | une des neuf places, la distance aux bords, et une rotation quelconque |
| **Couleur** | auto : blanche, ou foncée là où la photographie est claire dessous ; ou celle que vous choisissez ; ou celle de l'image. En noir et blanc, toujours grise |
| **Opacité**, **Ombre** | combien elle se voit, et une ombre douce pour la lire sur tous les fonds |
| **Répéter sur l'image** | un filigrane sur toute la photographie, pour les épreuves |

Un champ sans valeur disparaît avec ce qui le sépare du précédent :
`{film} · {camera}` donne le film seul quand l'appareil n'est pas connu.
Une ligne dont tous les champs sont vides n'est pas écrite. La fenêtre dit,
sous le texte, quels champs n'ont pas de valeur sur la vue montrée.

Pour quelques vues, sélectionnez-les : **Signature**, au-dessus de la table
lumineuse (l'onglet **Export** ouvert) ou dans leur menu, les signe d'une autre
(un autre coin) ou pas du tout.

Celle du rouleau est la clé `signature` de `plenka.toml`, celle d'une vue la
même clé de ses `[frames.N]`. En ligne de commande, `--signature <nom>` prend
la place de celle du rouleau, `--signature none` laisse les positifs sans
signature, et `--signature-on <recette>` ne signe que les fichiers de cette
recette (à répéter pour plusieurs ; la clé `signature-on`) :

```sh
plenka convert 2026-014/ -o web/ --format jpeg --resize 2048 --signature petite
```

Elles sont enregistrées dans [`signatures.toml`](signatures-file.md).

## Bordures

Une bordure peut entourer les positifs à l'export : les scans et les réglages
des vues ne changent jamais, ni les fichiers DNG. Comme les signatures, les
bordures sont les vôtres, pour tous vos rouleaux, et chaque rouleau choisit
la sienne ; il n'y en a pas par défaut.

1. Dans l'onglet **Export**, choisissez-en une dans la liste **Bordure** :
   blanc fin, un filet autour de l'image, passe-partout, photo instantanée…
   **Filet noir sur blanc** est celui des tirages qui montrent le bord du
   négatif : contre l'image, sur le papier blanc. Les photographes le
   tiraient pour que la presse ne recadre pas leur choix ; **Passe-vue limé**
   a le bord irrégulier d'un passe-vue limé à la main.
2. Elle va sur tous les fichiers du rouleau, sauf les DNG, et les vues sont
   montrées dedans tant que l'onglet est ouvert. Avec plusieurs recettes,
   **sur :** dit quels fichiers la prennent.

Pour quelques vues, sélectionnez-les : **Bordure**, au-dessus de la table
lumineuse ou dans leur menu, leur en donne une autre, ou aucune.

**Modifier…** ouvre la fenêtre des bordures, pour les changer ou faire les
vôtres : la liste à gauche (**Ajouter** dessous, les icônes d'une bordure la
dupliquent ou la retirent), la vue sélectionnée dans la bordure, et ses
réglages ; **Utiliser pour ce rouleau** la choisit. Une bordure supprimée peut
être **remise** tant que la fenêtre est ouverte ; celle des signatures fait de
même. Une bordure renommée est suivie par le rouleau ouvert ; les autres
rouleaux qui la nomment le disent dans leur onglet **Export**.

![Les bordures](images/borders.webp)
*La fenêtre des bordures.*

| Réglage | Clé | |
|---|---|---|
| **Largeur** | `width` | la bordure, sur chaque côté |
| **Couleur** | `color` | `white` (blanc), `black` (noir), `gray` (gris), `off-white` (blanc cassé) ou une autre (`#rrggbb`). En noir et blanc, toujours grise |
| **En plus, en bas** | `bottom` | ajouté en bas, comme sur une photo instantanée ou un passe-partout |
| **Filet** | `line` | l'épaisseur d'un filet autour de l'image, avec une bordure ou seul |
| **Couleur du filet**, **Écart** | `line-color`, `gap` | sa couleur, et sa distance à l'image (0 : contre elle) |
| **Bord irrégulier** | `rough` | l'irrégularité du bord extérieur du filet, de 0 (droit) à 100 ; la même sur toutes les vues, comme un rouleau tiré avec un seul passe-vue |

Les longueurs (toutes sauf `rough`) sont en pourcentage du petit côté de
l'image : le même aspect à toutes les tailles. La taille de la recette est
celle du fichier, bordure comprise ; la résolution du tirage reste celle de
l'image. Pour un fichier carré ou 4:5, réglez les **Proportions** de la
[recette](#recettes) ; sans recette, avec `-o`, la clé `ratio` (`ratio=4:5`),
et `turn=false` pour les prendre telles quelles.

Elles sont enregistrées dans [`borders.toml`](borders-file.md). Celle du
rouleau est la clé `border` de `plenka.toml`, celle d'une vue la même clé de
ses `[frames.N]` ; ce peut être aussi les valeurs mêmes d'une bordure. En
ligne de commande, `--border` prend la place de celle du rouleau, par son nom
ou par les clés ci-dessus ; un nombre seul est la largeur. Les bordures
fournies par plenka y portent leur nom anglais, que donne `plenka borders` :

```sh
plenka convert 2026-014/ --border "Black line on white"    # sur tous sauf les DNG
plenka convert 2026-014/ --border 5 --border-on jpeg          # sur le JPEG seul
plenka convert 2026-014/ -o web/ --format jpeg --resize 1920 --border 5
plenka convert 2026-014/ -o web/ --format jpeg --resize 1080 --border width=4,color=black,ratio=1:1
```

### Une légende dans la bordure

Une [signature](#signatures-et-filigranes) peut s'écrire dans la bordure
plutôt que sur la photographie : dans la fenêtre des signatures, **Posée** :
**Dans la bordure**. Elle va sous la photographie, ou au-dessus, alignée sur
ses côtés ou son milieu. Son texte peut venir des informations du rouleau,
comme `{film} · {camera} · {year}`. Choisissez-la comme **Signature** du
rouleau, avec une bordure large en bas (**Photo instantanée**,
**Passe-partout**). Si la bordure est
trop mince, elle est réduite pour y tenir ; sans bordure, elle va sur la
photographie.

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
| `{film}`, `{camera}` | le film, l'appareil des [informations](information.md) |
| `{date}` | la **Prise de vue** de la vue, telle qu'elle y est écrite |
| `{recipe}` | le nom de la recette |

Ce que les informations ne disent pas est omis, avec ce qui le sépare :
`{date}-{film}-{frame}` donne `2026-07-20-Portra 400-01`, ou `Portra 400-01`
sans date.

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
