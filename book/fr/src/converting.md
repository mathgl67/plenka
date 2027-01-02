# plenka convert

Les scans linéaires gardent tout : un rouleau peut être converti à
nouveau à tout moment, sans numériser :

```sh
plenka convert 2026-014/
plenka convert 2026-014/ --export jpeg --export dng
plenka convert 2026-014/ -o ailleurs/ --format jpeg --resize 2048
plenka convert 2026-014/03.tiff -o vue3.jpg
```

- Le dossier d'un rouleau vaut pour ses scans de vues.
- Sans `-o`, le rouleau est exporté par ses [recettes](exporting.md#recettes)
  (la clé `export` de son `plenka.toml`, sinon les recettes exportées par
  défaut), chacune dans son dossier du rouleau : `2026-014/tiff/`…
  `--export` nomme les recettes à la place ; avec `-o` aussi, leurs
  dossiers vont là.
- Avec `-o` et sans `--export`, les positifs sont écrits comme le disent
  les options (`--format`, `--resize`, `--extra`…) : avec plusieurs scans
  `-o` est un dossier (créé s'il manque), avec un seul un nom de fichier,
  `.tiff`, `.jpg` ou `.dng` (`-o photo.jpg` choisit le JPEG), ou un dossier
  terminé par `/`. Sans `-o`, ou avec `--export`, ces options sont
  refusées : les recettes décident.
- Les fichiers déjà là sont remplacés ; une ligne dit combien.
- `<nom>-ir.tiff` à côté d'un scan sert de passe infrarouge (`--no-ice`
  pour s'en passer). Les passes infrarouges, les aperçus et les positifs
  sont ignorés : `2026-014/*.tiff` ne prend que les vues.
- Le [`plenka.toml`](settings-file.md) du rouleau est lu s'il est là : les
  réglages faits dans l'interface s'appliquent.

Ce que fait la conversion, étape par étape, est dans [Du négatif au
positif](conversion.md).

## Options

`plenka convert -h` donne les options courantes, `--help` toutes.

Les options ci-dessous sont aussi des réglages de l'interface et des clés de
[`plenka.toml`](settings-file.md) (sans leur `--`), sauf `--no-ice`,
`--contact`, `--roll` et `--settings`, qui valent pour une seule fois.

### Ton

| Option | Défaut | |
|---|---|---|
| `--exposure auto\|<diaphs>` | auto | auto met la moyenne logarithmique à 18 % de gris, mais moins sur les scènes claires (intérieurs blancs, contre-jour) pour que leurs 5 % les plus clairs gardent du détail ; `0` met le blanc sur la plus haute lumière |
| `--contrast -1.5..4` | 0 | contraste autour du gris moyen (pente des tons × (1 + contraste/2)), sur la luminance pour que les teintes restent. Au-delà de 1, aussi dur que les papiers les plus durs ; le curseur de l'interface va de -1 à 1, sa case prend le reste |
| `--curve x:y,…` | aucune | une [courbe](tone.md#la-courbe) à points sur les niveaux de gris du positif, ou une classique par son nom : voir [sous le tableau](#les-valeurs-de---curve). Pas en DNG |
| `--black-point auto\|<d>\|r,g,b` | auto | négatifs : la densité du film (au-dessus de la base) rendue noire : une valeur en N&B, r,g,b en couleur (les ombres rendues neutres). auto : mesurée sur le rouleau (`--black-clip`) |
| `--white-point auto\|<d>\|r,g,b` | auto | de même pour le blanc (les hautes lumières rendues neutres). Un point blanc réglé est blanc : l'exposition automatique vaut alors 0 |
| `--local 0..1` | 0.5 | ton local, comme le masquage d'un tireur : les grandes zones claires et sombres vont vers le gris moyen, le détail fin reste, sans halo autour des fenêtres. Les intérieurs blancs gardent leur texture, les pièces à contre-jour s'ouvrent, les ciels blancs retrouvent leurs nuages. `0` désactivé, `1` paraît plat |
| `--highlights -1..1` | 0 | les zones claires seules plus sombres (sous 0 : un ciel presque blanc retrouve ses nuages) ou plus claires, de 1,25 diaph au plus ; le gris moyen, la matière et les teintes ne bougent pas. Pas sur le DNG |
| `--shadows -1..1` | 0 | les zones sombres seules plus claires (au-dessus de 0) ou plus sombres, de 2 diaphs au plus ; de même. Pas sur le DNG |
| `--clarity 0..1` | 0 | contraste local : la texture de quelques centièmes de l'image (le modelé d'un visage, l'écorce, les nuages) ressort ; pas de halo sur les bords forts, le grain est épargné, l'effet s'efface dans les ombres profondes et près du blanc. `1` double le contraste de cette texture (au plus 1 diaph) |
| `--toning <virage>` | none | noir et blanc : le positif coloré comme par un bain de virage, ses tons inchangés : `selenium`, `sepia`, `gold` (or), `selenium-gold` (sélénium et or), ou les teintes des ombres et des hautes lumières, `TEINTE:FORCE,TEINTE:FORCE` (degrés : 30 rouge, 70 brun, 110 jaune, 145 vert, 260 bleu, 330 pourpre ; force de 0 à 100). Les fichiers sont alors en couleur. Voir [Le virage](black-and-white.md#le-virage). Pas sur le DNG |
| `--vignette -3..3` | 0 | vignetage : l'exposition ajoutée dans les coins de l'image, en diaphs. Négatif, il les assombrit, comme un tireur qui fait venir les bords ; positif, il les éclaircit. Il suit le recadrage, les teintes restent, et il passe avant l'épaule : un ciel clair dans un coin retrouve de la matière. Pas sur le DNG |
| `--vignette-size 0..1` | 0.2 | la part de l'image que le vignetage laisse intacte, du centre (0) aux coins (1) ; plus petite, le dégradé est plus large et plus doux |
| `--zone <masque>` | aucun | une partie de l'image plus claire, plus sombre, plus vive : un dégradé, un cercle ou des traits de pinceau, et ce qu'il change, par exemple `"gradient:30,4,30,20;exposure=-0.8"` ; à répéter pour en donner plusieurs. Voir [Éclaircir ou assombrir une partie de l'image](masks.md). Pas sur le DNG |
| `--shoulder <coude>` | 0.6 | les hautes lumières au-dessus s'adoucissent vers le blanc au lieu d'être écrêtées ; `1` le désactive |
| `--preserve-hue <0..1>` | 0 | couleur : combien l'épaule garde la teinte des couleurs vives (adoucies canal par canal, un coucher de soleil orange tire au jaune et un ciel bleu au cyan) |
| `--film-gamma` | 0.6 | contraste du film, environ 0,55–0,7 pour un développement normal : plus bas donne plus de contraste |
| `--black-clip`, `--white-clip` | 0.1 | pourcentage de pixels écrêtés au noir, au blanc, là où les points noir et blanc sont automatiques |
| `--frame-exposure 0..1` | 0.5 ; 0 en diapositive | à quel point l'exposition automatique de chaque vue va de celle du rouleau (0 : une vue sombre reste sombre) à la sienne (1 : toutes les vues aussi claires). Une exposition donnée pour le rouleau décale toutes ses vues d'autant. Pas avec un point blanc réglé à la main, ni `--per-frame` |
| `--adapt 0..1` | 0 | à quel point chaque vue s'écarte de l'analyse du rouleau vers ses propres points noir et blanc (au plus 0,15 de densité, et une petite part de sa dominante). Effet faible |
| `--per-frame` | | une analyse par vue au lieu d'une par rouleau |
| `--black r,g,b` | mesuré | le niveau du noir du scanner ; `scan-frames` le mesure sur le porte-film |
| `--base <t>` ou `--base r,g,b` | estimée | transmission de la base du film : une valeur en N&B, une par canal en couleur ; par défaut la médiane des vues |

#### Les valeurs de `--curve`

- Des points `x:y`, de 0 à 1, tels qu'affichés : la courbe y passe en douceur,
  sans jamais les dépasser. `0.25:0.2,0.75:0.8` donne plus de contraste.
- Les extrémités sont `0:0` et `1:1` sauf si elles sont données : `0:0.05`
  relève les noirs, `1:0.95` baisse les blancs.
- Une classique, par son nom : `linear`, `low-contrast`, `medium-contrast`,
  `strong-contrast`, `matte`, `brighter`, `darker`, `open-shadows`.

Elle agit sur la luminance, pour que les teintes restent.

### Couleur

| Option | Défaut | |
|---|---|---|
| `--saturation -1..1` | 0 | saturation : la chroma des couleurs mise à l'échelle dans un espace perceptuel (Oklab), teinte et luminance gardées ; `-1` donne du gris, `1` double la chroma. Une couleur rendue plus vive que ce que l'espace de sortie contient est ramenée à son bord avec sa teinte |
| `--vibrance -1..1` | 0 | saturation des couleurs ternes seulement : la peau et le feuillage gagnent, les couleurs vives restent telles quelles |
| `--balance r,g,b` | 0,0,0 | correction en diaphs en plus de la balance automatique : `0,-0.15,0` retire une dominante verte, `+0.1,0,-0.1` réchauffe |
| `--balance-shadows r,g,b`, `--balance-highlights r,g,b` | 0,0,0 | la même pour les ombres ou les hautes lumières seules (-1 à 1), le gris moyen gardé : [une dominante dans l'une d'elles](color.md#une-dominante-dans-les-ombres-ou-les-hautes-lumières-seulement) |
| `--slide-color 0..1` | 1 en diapositive | diapositives : à quel point les couleurs propres au scanner sont corrigées ; voir [Travailler des diapositives](slides.md#les-couleurs-du-scanner) |
| `--restore 0..1` | 0 | restaurer les couleurs d'un film délavé : voir [Couleurs délavées](color.md#un-film-délavé) |
| `--neutral-mids 0..1` | 1 | neutraliser les tons moyens presque gris en ajustant le contraste de chaque canal (retire les dominantes des tons moyens ; les sujets très colorés ne comptent pas) ; `0` s'en tient aux plages de densité |

### Géométrie

| Option | Défaut | |
|---|---|---|
| `--crop auto\|none` | auto | recadrer chaque vue sur l'image : le porte-film et le film clair autour sont rognés (2,5 mm par côté ; jusqu'à 6 mm quand le bord de l'image d'un négatif se voit plus loin, 8 mm sur les diapositives). Sur un rouleau, les vues partagent une taille d'image, qui place les bords qu'une vue n'a pas trouvés |
| `--picture L,T,W,H` | | l'image réglée à la main au lieu de `--crop` : gauche, haut, largeur, hauteur en mm dans le scan redressé (un réglage de vue ; l'outil Recadrage de l'interface la dessine) |
| `--ratio` | free | les proportions de l'image, du grand côté au petit : un format de film (`135`, `645`, `6x6`, `6x7`, `4x5`…), `L:H` (`3:2`, `7:5`, `2.35:1`) ou un nombre ; tournées comme l'image, qui y est recadrée autour de son centre (trouvée ou réglée à la main) ; `free` la garde telle quelle. Une vue peut avoir les siennes, `free` compris |
| `--angle` | 0 | tourner l'image de quelques degrés, de -45 à 45, positif dans le sens des aiguilles d'une montre tel que le positif est vu (un horizon remis droit). L'image, trouvée ou réglée à la main, est prise dans le scan ainsi tourné, rétrécie autour de son centre jusqu'à ce qu'aucun coin ne montre ce qui est hors d'elle (le porte-film, ou au-delà du scan pour une image réglée à la main). D'ordinaire un réglage de vue |
| `--perspective` | none | redresser des lignes fuyantes : `V,H`, `V,H,F` ou `auto`, voir [sous le tableau](#les-valeurs-de---perspective). D'ordinaire un réglage de vue |
| `--stretch` | 0 | après `--perspective` et `--angle`, pourcentage ajouté à la hauteur de l'image sur le scan par rapport à sa largeur, de -50 à 100, sa surface gardée |
| `--deskew auto\|none` | auto | redresser chaque vue avant le recadrage, d'après les bords de l'image sur le film clair (au plus 3° ; moins d'une seconde par vue) |
| `--rotate` | auto | sens horaire : `0`, `90`, `180`, `270` ou `auto`, un par vue, `N=angle` pour la vue N (voir [Tourner une vue](crop.md#tourner-une-vue)) |
| `--mirror` | | retourner gauche-droite d'abord, pour un film numérisé côté émulsion vers le haut (le texte se lit à l'envers) |
| `--frame-size` | | le format du film : la taille de l'image pour le recadrage quand le rouleau a trop peu de vues pour la mesurer |

#### Les valeurs de `--perspective`

- `V,H` : comme si l'appareil n'avait pas été pointé de `V` degrés vers le haut
  et `H` degrés vers la droite (négatif : vers le bas, la gauche ; de -45 à
  45). Le haut et la droite sont ceux du scan, avant `--rotate` et `--mirror`.
- `V,H,F` : avec un objectif de `F` mm pour une image de 36 mm de long (27 par
  défaut) ; il change les proportions.
- `auto` la trouve, et la rotation qui va avec, d'après les lignes droites de
  chaque vue. Rien ne change quand elles sont trop peu nombreuses, ne
  s'accordent pas ou demandent plus de 15°.

Voir [Redresser un bâtiment](crop.md#redresser-un-bâtiment).

### Netteté et grain

| Option | Défaut | |
|---|---|---|
| `--deblur <µm>` | 0 | netteté de capture : le flou du scanner (une tache de cette taille sur le film) défait par déconvolution sur le scan linéaire, avant l'inversion, sans halo ; essayer 5 à 10. Plus lent : quelques secondes par vue en pleine taille |
| `--sharpen <quantité>` | 0.5 | masque flou sur la luminance (sans franges colorées) : `0` désactivé, `1` le détail doublé. Pas en DNG |
| `--sharpen-radius <µm>` | 10 | rayon sur le film, pour qu'un réglage ait le même effet à toute résolution (le V850 résout environ 10 µm) |
| `--sharpen-threshold` | 0.01 | le détail plus faible n'est pas renforcé, ce qui épargne le grain fin et le bruit |
| `--grain 0..1` | 0 | adoucit le grain de luminance, en gardant les contours, d'après le grain mesuré sur chaque vue à chaque niveau (ombres, tons moyens, hautes lumières) ; `0.5` adoucit, `1` commence à paraître lisse |
| `--color-noise 0..1` | 1 | film couleur : retire les marbrures colorées du grain, la couleur lissée le long des contours de l'image, la luminance intacte |

### Nettoyage

| Option | Défaut | |
|---|---|---|
| `--no-ice` | | ne pas utiliser les passes infrarouges trouvées à côté des scans |
| `--ice-width`, `--ice-threshold` | 0.4 mm, 0.08 | nettoyage infrarouge : plus grand défaut retiré, et baisse d'infrarouge qui marque un défaut |
| `--dust` | | [retrait des points de poussière](dust.md) sans infrarouge : en N&B, et sur les scans couleur sans passe infrarouge |
| `--dust-size`, `--dust-strength` | 0.5 mm, 6 | plus grande poussière retirée (0,15 mm au plus en couleur), et seuil (plus haut en retire moins) |
| `--dust-uniformity` | 12 | une poussière doit ressortir de ce nombre d'écarts types sur ses abords, ce qui épargne les hautes lumières de l'image ; `0` le désactive |
| `--dust-warn <pour cent>` | 1.5 | signaler les vues dont la passe infrarouge trouve plus de défauts (rouleaux propres : 0,2–0,6 %) ; `0` le désactive |
| `--dust-warn-specks <par cm²>` | 15 | avec `--dust` : signaler les vues avec plus de poussières (rouleaux propres : 5–11) ; `0` le désactive |
| `--retouch <retouche>` | aucune | un défaut couvert par un endroit propre voisin, par exemple `"heal:0.3:12.4,8.1"` ; à répéter pour en donner plusieurs. Voir [Retoucher à la main](retouch.md). Pas sur le DNG |

### Sortie

| Option | Défaut | |
|---|---|---|
| `--name <modèle>` | `{number}-{frame}` | le nom des positifs dans le dossier de sortie (voir [Noms](exporting.md#noms)) |
| `--export <recette>` | celles du rouleau, sinon celles par défaut | exporter par cette [recette](exporting.md#recettes), dans son dossier ; à répéter pour plusieurs |
| `--signature <nom>` | aucune | poser cette [signature](signatures.md#signatures-et-filigranes) sur les positifs qu'écrit `-o` ; avec des recettes, par celles qui prennent la signature, à la place de celle du rouleau ; `none` : non signés |
| `--signature-on <recette>` | toutes | ne signer que les fichiers de cette recette ; à répéter pour plusieurs |
| `--border <bordure>` | aucune | mettre cette [bordure](signatures.md#bordures) autour des positifs, comme `--signature` : le nom d'une des vôtres, `5`, `width=5,color=black,line=0.3…`, ou `none` ; `--resize` donne alors la taille bordure comprise (pas en DNG) |
| `--border-on <recette>` | toutes | ne mettre la bordure que sur les fichiers de cette recette ; à répéter pour plusieurs |

Avec `-o` et sans `--export` seulement :

| Option | Défaut | |
|---|---|---|
| `--format tiff\|jpeg\|dng` | d'après `-o`, sinon tiff | format des positifs |
| `--output-depth 8\|16` | 16 | bits par échantillon d'un TIFF |
| `--compression lossless\|none` | lossless | TIFF et DNG compressés sans perte, ou non (voir [Compression](output-formats.md#compression)) |
| `--jpeg-quality` | 92 | qualité JPEG |
| `--resize <px>` | | le positif réduit à ce grand côté (jamais agrandi ; pas en DNG) |
| `--extra <format:px>` | | aussi une copie réduite, `jpeg` ou `tiff`, en `<positif>-<px>.<ext>` ; à répéter pour plusieurs |
| `--color-space` | srgb | `srgb`, `adobe-rgb` ou `prophoto` : voir [Espaces couleur](output-formats.md#espaces-couleur) |

### Film et réglages du rouleau

| Option | Défaut | |
|---|---|---|
| `--film negative\|slide` | celui du rouleau | le film : négatifs inversés, diapositives seulement exposées (voir [Travailler des diapositives](slides.md)) ; par défaut `film` dans `plenka.toml`, sinon négatif |
| `--settings <fichier>` | `plenka.toml` | le fichier de réglages du rouleau |
| `--preset <nom>` | | les réglages d'un [préréglage](presets.md), devant ceux du rouleau et derrière les options données ; à répéter pour plusieurs, le dernier l'emporte |

### Planche contact

| Option | Défaut | |
|---|---|---|
| `--contact <fichier.pdf>` | | écrire aussi une planche contact |
| `--contact-sheet` | | la même, en `<numéro>-contact.pdf` dans le dossier du rouleau (ou à côté des positifs, avec `-o` seul) |
| `--roll <fichier>` | `roll.toml` | les informations du rouleau |
| `--contact-row N` | | vues par bande, pour les scans qui n'enregistrent pas leur place |
| `--contact-turn auto\|0\|180` | auto | bandes comme numérisées, ou retournées |
| `--contact-orientation auto\|portrait\|landscape` | auto | le sens de la page A4 (portrait, paysage) |

Voir [Planche contact](contact-sheet.md).
