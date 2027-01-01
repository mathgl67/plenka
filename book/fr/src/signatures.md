# Signer et encadrer les positifs

Une signature, un filigrane, une légende ou une bordure s'ajoutent à
l'[export](exporting.md) seulement. Les scans, les réglages des vues et les
fichiers DNG ne changent jamais.

## Signatures et filigranes

Une signature est un texte ou une image (votre signature manuscrite, un
logo) posé sur les positifs quand on les exporte.

Les signatures sont les vôtres, pour tous vos rouleaux ; chaque rouleau
choisit la sienne, aucune par défaut.

1. À l'étape **Exporter**, **Modifier…** à côté de **Signature** ouvre leur
   fenêtre : **Ajouter** en crée une, que l'on voit sur une vue pendant qu'on la
   règle ; faites-la glisser vers une des neuf places.
2. Cochez-y **Utiliser pour ce rouleau**, ou choisissez-la dans la liste
   **Signature**.
3. Elle va sur tous les fichiers du rouleau, sauf les DNG, et les vues sont
   montrées avec elle, sur la planche et en grand, à l'étape
   **Exporter**.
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

Pour quelques vues, sélectionnez-les : **Signature**, dans le panneau
ou dans leur menu, les signe d'une autre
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

Une bordure peut entourer les positifs à l'export. Comme les signatures, les
bordures sont les vôtres, pour tous vos rouleaux, et chaque rouleau choisit
la sienne ; il n'y en a pas par défaut.

1. À l'étape **Exporter**, choisissez-en une dans la liste **Bordure** :
   blanc fin, un filet autour de l'image, passe-partout, photo instantanée…
   **Filet noir sur blanc** est celui des tirages qui montrent le bord du
   négatif : contre l'image, sur le papier blanc. Les photographes le
   tiraient pour que la presse ne recadre pas leur choix ; **Passe-vue limé**
   a le bord irrégulier d'un passe-vue limé à la main.
2. Elle va sur tous les fichiers du rouleau, sauf les DNG, et les vues sont
   montrées dedans à cette étape. Avec plusieurs recettes,
   **sur :** dit quels fichiers la prennent.

Pour quelques vues, sélectionnez-les : **Bordure**, dans le panneau ou
dans leur menu, leur en donne une autre, ou aucune.

**Modifier…** ouvre la fenêtre des bordures, pour les changer ou faire les
vôtres : la liste à gauche (**Ajouter** dessous, les icônes d'une bordure la
dupliquent ou la retirent), la vue sélectionnée dans la bordure, et ses
réglages ; **Utiliser pour ce rouleau** la choisit. Une bordure retirée peut
être remise (**Remettre**) tant que la fenêtre est ouverte ; celle des signatures fait de
même. Une bordure renommée est suivie par le rouleau ouvert ; les autres
rouleaux qui la nomment le disent à leur étape **Exporter**.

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
[recette](exporting.md#recettes) ; sans recette, avec `-o`, la clé `ratio` (`ratio=4:5`),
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
