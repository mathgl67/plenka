# Exporter les positifs

## Dans l'interface

Cliquez sur **Exporter les positifs**, ou appuyez sur
<kbd>Ctrl</kbd>+<kbd>E</kbd> deux fois (la première montre l'onglet
**Export**). Les fichiers vont dans le dossier du rouleau :
`tiff/` par défaut. Pour choisir ce qui est écrit, ouvrez l'onglet
**Export** et cochez une ou plusieurs recettes.

![L'onglet Export](images/export.webp)
*L'onglet Export, une planche contact demandée.*

Si les dossiers contiennent déjà un export précédent, plenka demande avant
de les vider : voir [L'onglet Export](export.md). Pour exporter quelques
vues, sélectionnez-les et cliquez **Exporter la sélection** : voir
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
taille, exportée par défaut), `jpeg` et `dng`. **Recettes…** ouvre une
fenêtre où on les règle : la liste à gauche dit ce que chacune écrit
(**Ajouter** dessous, les icônes d'une recette la dupliquent ou la
retirent), ses champs sont à côté, avec en bas un exemple du fichier
qu'elle écrit ; à droite, la vue sélectionnée telle que la recette l'écrit,
avec sa signature et sa bordure.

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
| **Signature** | la [signature](#signatures-et-filigranes) posée sur ses positifs ; aucune par défaut (pas pour le DNG) ; **Modifier…** l'ouvre, **‹ Recettes** revient |
| **Bordure** | une [bordure](#bordures) autour de ses positifs ; aucune par défaut (pas pour le DNG) |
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

1. Dans l'onglet **Export**, **Signatures…** ouvre leur fenêtre : on en
   **ajoute** une, et on la voit sur une vue pendant qu'on la règle ;
   glissez-l'y vers une des neuf places.
2. **Recettes…** : choisissez-la comme **Signature** des recettes qui
   signent, le JPEG pour le web par exemple, et pas les tirages.
3. Dans la vue d'une image, le bouton **À l'export**, présent dès qu'une
   recette du rouleau signe, la montre sur la photographie telle que
   l'export l'écrira.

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

Pour une seule vue, sélectionnez-la : l'onglet **Export** a alors une ligne
pour elle, pour la signer d'une autre signature (un autre coin) ou pas du
tout.

En ligne de commande, `--signature <nom>` signe ce qu'écrit `-o` ; avec des
recettes, elle remplace la signature de celles qui en ont une, et
`--signature none` les laisse sans signature :

```sh
plenka convert 2026-014/ -o web/ --format jpeg --resize 2048 --signature petite
```

Elles sont enregistrées dans [`signatures.toml`](signatures-file.md).

## Bordures

Une recette peut mettre une bordure autour de ses positifs, à l'export : les
scans et les réglages des vues ne changent jamais, ni les fichiers DNG.

1. Dans l'onglet **Export**, **Recettes…** : choisissez la recette, puis un
   **Style** sous **Bordure** (blanc fin, un filet autour de l'image,
   passe-partout, photo instantanée…). **Blanc, filet noir** est celui des
   tirages qui montrent le bord du négatif : contre l'image, sur le papier
   blanc. Les photographes le tiraient pour que la presse ne recadre pas leur
   choix ; **Passe-vue limé** a le bord irrégulier d'un passe-vue limé à la
   main.
2. Réglez-la plus finement si vous voulez : la photographie de droite suit.
3. Dans la vue d'une image, le bouton **À l'export** la montre autour de la
   photographie.

| Réglage | Clé | |
|---|---|---|
| **Largeur** | `width` | la bordure, sur chaque côté |
| **Couleur** | `color` | `white` (blanc), `black` (noir), `gray` (gris), `off-white` (blanc cassé) ou une autre (`#rrggbb`). En noir et blanc, toujours grise |
| **En plus, en bas** | `bottom` | ajouté en bas, comme sur une photo instantanée ou un passe-partout |
| **Filet** | `line` | l'épaisseur d'un filet autour de l'image, avec une bordure ou seul |
| **Couleur du filet**, **Écart** | `line-color`, `gap` | sa couleur, et sa distance à l'image (0 : contre elle) |
| **Bord irrégulier** | `rough` | l'irrégularité du bord extérieur du filet, de 0 (droit) à 100 ; la même sur toutes les vues, comme un rouleau tiré avec un seul passe-vue |
| **Proportions** | `ratio` | la largeur et la hauteur du fichier, `1:1`, `4:5`… : la bordure s'agrandit pour y arriver, l'image n'est jamais coupée |
| **tournées comme l'image** | `turn` | les proportions suivent l'image, `3:2` devenant 2:3 autour d'une image verticale ; décochée (`false`), prises telles quelles, pour un 4:5 vertical quelle que soit l'image |

Les longueurs (toutes sauf `rough`) sont en pourcentage du petit côté de l'image : le même aspect à
toutes les tailles. La taille de la recette est celle du fichier, bordure
comprise ; la résolution du tirage reste celle de l'image.

Les clés sont celles de [`recipes.toml`](recipes-file.md), où une bordure
peut aussi s'écrire à la main :

```toml
[web]
format = "jpeg"
size = 1920
border = { width = 5, color = "black", line = 0.3, line-color = "white", gap = 1 }

[carre]
format = "jpeg"
size = 1080
border = { width = 4, color = "white", ratio = "1:1" }
```

### Une légende dans la bordure

Une [signature](#signatures-et-filigranes) peut s'écrire dans la bordure
plutôt que sur la photographie : dans la fenêtre des signatures, **Posée** :
**Dans la bordure**. Elle va sous la photographie, ou au-dessus, alignée sur
ses côtés ou son milieu. Son texte peut venir des informations du rouleau,
comme `{film} · {camera} · {year}`. Choisissez-la comme **Signature** de la
recette, avec une bordure large en bas (**Photo instantanée**,
**Passe-partout**). Si la bordure est trop mince, elle est réduite pour y
tenir ; sans bordure, elle va sur la photographie.

En ligne de commande, `--border` en met une autour de ce qu'écrit `-o`, avec
les mêmes clés ; un nombre seul est la largeur :

```sh
plenka convert 2026-014/ -o web/ --format jpeg --resize 1920 --border 5
plenka convert 2026-014/ -o web/ --format jpeg --resize 1080 --border width=4,color=black,ratio=1:1
```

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
