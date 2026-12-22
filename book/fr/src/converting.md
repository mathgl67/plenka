# Convertir : convert

Les scans linéaires gardent tout : un rouleau peut être converti à
nouveau à tout moment, sans numériser :

```sh
plenka convert rouleau1/
plenka convert rouleau1/ --export jpeg --export dng
plenka convert rouleau1/ -o ailleurs/ --format jpeg --resize 2048
plenka convert rouleau1/03.tiff -o vue3.jpg
```

- Le dossier d'un rouleau vaut pour ses scans de vues.
- Sans `-o`, le rouleau est exporté par ses [recettes](export.md#recettes)
  (la clé `export` de son `plenka.toml`, sinon les recettes exportées par
  défaut), chacune dans son dossier du rouleau : `rouleau1/tiff/`…
  `--export` nomme les recettes à la place ; avec `-o` aussi, leurs
  dossiers vont là.
- Avec `-o` et sans `--export`, les positifs sont écrits comme le disent
  les options (`--format`, `--resize`, `--extra`…) : avec plusieurs scans
  `-o` est un dossier existant, avec un seul un nom de fichier
  (`-o photo.jpg` choisit le JPEG).
- `<nom>-ir.tiff` à côté d'un scan sert de passe infrarouge (`--no-ice`
  pour s'en passer). Les passes infrarouges, les aperçus et les positifs
  sont ignorés : `rouleau1/*.tiff` ne prend que les vues.
- Le [`plenka.toml`](settings-file.md) du rouleau est lu s'il est là : les
  réglages faits dans l'interface s'appliquent.

## Un rouleau, un rendu

Le rouleau entier est analysé ensemble : base du film, balance des
couleurs, contraste et exposition, comme des tirages faits au même réglage
d'agrandisseur. Les vues d'une même scène se ressemblent alors, et une vue
sombre reste sombre. `--per-frame` analyse au contraire chaque vue seule
(vues de films différents, bandes d'essai), et `--adapt` laisse chaque vue
s'écarter un peu du rouleau.

## Diapositives

`--film slide` (noté `film = "slide"` dans `plenka.toml` quand le rouleau
est numérisé en diapositives, et **Film** dans les réglages de l'interface)
n'inverse pas : les couleurs et le contraste de la diapositive sont gardés,
et une seule exposition est réglée pour tout le rouleau. Le ton local est
alors désactivé et l'épaule des hautes lumières à 0.85, sauf si vous les
réglez ; la base et le gamma du film, les tons moyens neutres et les
options d'écrêtage ne font rien.

Numérisez-les aussi en diapositives : numérisées en négatif couleur, leurs
ciels sont surexposés et leurs couleurs fausses.

> [!NOTE]
> Des diapositives ont été numérisées ainsi sur un V700, mais leurs
> couleurs n'ont pas encore été comparées à une diapositive sur une table
> lumineuse. Le nettoyage infrarouge peut prendre les traces d'argent de
> la Kodachrome pour des poussières : `--no-ice` dans ce cas.

## Couleurs délavées

Les colorants des vieux films couleur pâlissent, chacun à son rythme et
pas en proportion (les parties denses perdent davantage), et un voile
monte : les vieilles Ektachrome virent au rouge ou au magenta, les vieux
négatifs perdent le contraste d'une couche. `--restore 0..1` (**Restaurer
les couleurs délavées** dans l'interface) ramène les densités de chaque
couche sur celles de la couche la moins délavée (le vert sur un négatif),
mesurées sur les pixels presque gris de tout le rouleau : les sujets très
colorés ne votent pas. Un négatif délavé retrouve aussi le contraste
perdu, et les couleurs sont ravivées d'autant que le film a pâli. Chaque
diapositive est restaurée pour moitié seule (une diapositive pâlit selon
le temps qu'elle a été projetée), pour moitié comme le rouleau. `1` va
jusqu'au bout, `0` (par défaut) laisse le rendu tel qu'il était.

Sur un film qui n'a pas pâli, elle agit comme un fort équilibre du gris
sur le rouleau : un rouleau qui mêle intérieurs chauds et plein jour sort
plus froid au jour. Gardez-la pour les films délavés.

> [!NOTE]
> Essayée sur des films délavés synthétiques et sur des diapositives
> numérisées avec une dominante, pas encore sur un rouleau vraiment
> délavé : une numérisation d'un tel rouleau est bienvenue.

## Tourner les vues

Par défaut (`--rotate auto`), les positifs sont tournés dans le sens où
l'appareil était tenu ; `--rotate 0` les laisse comme ils ont été
numérisés.
Chaque côté de chaque vue est mesuré : sa luminosité, son uniformité (le
ciel, les plafonds et les murs en haut, un sol plus chargé en bas) et, en
couleur, son bleu (le ciel). Une vue prend le côté que ses indices
désignent, tirée vers le côté que désignent la plupart des vues du
rouleau : un rouleau pris l'appareil tenu d'une façon la suit, sauf si une
vue dit clairement autre chose.

Les choix sont affichés ; corrigez une vue par son numéro :
`--rotate auto,10=270`. Une liste donne un angle par vue, le dernier se
répétant : `--rotate 180,180,90`.

> [!NOTE]
> Sur les rouleaux d'essai, il a raison sur 47 vues sur 52. Un portrait
> parmi beaucoup de paysages est souvent manqué : une vue doit en dire
> plus que tout le rouleau.

## Options

Chaque option ci-dessous est aussi un réglage de l'interface et une clé de
[`plenka.toml`](settings-file.md) (sans son `--`).

### Ton

| Option | Défaut | |
|---|---|---|
| `--exposure auto\|<diaphs>` | auto | auto met la moyenne logarithmique à 18 % de gris, mais moins sur les scènes claires (intérieurs blancs, contre-jour) pour que leurs 5 % les plus clairs gardent du détail ; `0` met le blanc sur la plus haute lumière |
| `--contrast -1..1` | 0 | contraste autour du gris moyen (pente des tons × 1 + contraste/2), sur la luminance pour que les teintes restent |
| `--curve x:y,…` | aucune | une courbe à points sur les niveaux de gris du positif (de 0 à 1, tels qu'affichés), sur la luminance pour que les teintes restent ; la courbe passe par les points en douceur, sans jamais les dépasser. `0.25:0.2,0.75:0.8` donne plus de contraste ; les extrémités sont `0:0` et `1:1` sauf si elles sont données (`0:0.05` relève les noirs, `1:0.95` baisse les blancs). Ou une classique par son nom : `linear`, `low-contrast`, `medium-contrast`, `strong-contrast`, `matte`, `brighter`, `darker`, `open-shadows`. Pas en DNG |
| `--black-point auto\|<d>\|r,g,b` | auto | négatifs : la densité du film (au-dessus du support) rendue noire : une valeur en N&B, r,g,b en couleur (les ombres rendues neutres). auto : mesurée sur le rouleau (`--black-clip`) |
| `--white-point auto\|<d>\|r,g,b` | auto | de même pour le blanc (les hautes lumières rendues neutres). Un point blanc réglé est blanc : l'exposition automatique vaut alors 0 |
| `--local 0..1` | 0.5 | ton local, comme le masquage d'un tireur : les grandes zones claires et sombres vont vers le gris moyen, le détail fin reste, sans halo autour des fenêtres. Les intérieurs blancs gardent leur texture, les pièces à contre-jour s'ouvrent, les ciels blancs retrouvent leurs nuages. `0` désactivé, `1` paraît plat |
| `--clarity 0..1` | 0 | contraste local : la texture de quelques centièmes de l'image (le modelé d'un visage, l'écorce, les nuages) ressort ; pas de halo sur les bords forts, le grain est épargné, l'effet s'efface dans les ombres profondes et près du blanc. `1` double le contraste de cette texture (au plus 1 diaph) |
| `--shoulder <coude>` | 0.6 | les hautes lumières au-dessus s'adoucissent vers le blanc au lieu d'être écrêtées ; `1` le désactive |
| `--preserve-hue <0..1>` | 0 | couleur : combien l'épaule garde la teinte des couleurs vives (adoucies canal par canal, un coucher de soleil orange tire au jaune et un ciel bleu au cyan) |
| `--film-gamma` | 0.6 | contraste du film, environ 0,55–0,7 pour un développement normal : plus bas donne plus de contraste |
| `--black-clip`, `--white-clip` | 0.1 | pourcentage de pixels écrêtés au noir, au blanc, là où les points noir et blanc sont automatiques |
| `--adapt 0..1` | 0 | à quel point chaque vue s'écarte de l'analyse du rouleau vers ses propres points noir et blanc et sa propre exposition (au plus 0,15 de densité, une petite part de sa dominante et 1 diaph). Effet faible, pour un rouleau aux expositions très inégales |
| `--per-frame` | | une analyse par vue au lieu d'une par rouleau |
| `--black r,g,b` | mesuré | le niveau du noir du scanner ; `scan-frames` le mesure sur le porte-film |
| `--base <t>` ou `--base r,g,b` | estimée | transmission de la base du film : une valeur en N&B, une par canal en couleur ; par défaut la médiane des vues |

### Couleur

| Option | Défaut | |
|---|---|---|
| `--saturation -1..1` | 0 | saturation : la chroma des couleurs mise à l'échelle dans un espace perceptuel (Oklab), teinte et luminance gardées ; `-1` donne du gris, `1` double la chroma. Une couleur rendue plus vive que ce que l'espace de sortie contient est ramenée à son bord avec sa teinte |
| `--vibrance -1..1` | 0 | saturation des couleurs ternes seulement : la peau et le feuillage gagnent, les couleurs vives restent telles quelles |
| `--balance r,g,b` | 0,0,0 | correction en diaphs en plus de la balance automatique : `0,-0.15,0` retire une dominante verte, `+0.1,0,-0.1` réchauffe |
| `--restore 0..1` | 0 | restaurer les couleurs d'un film délavé : voir [Couleurs délavées](#couleurs-délavées) |
| `--neutral-mids 0..1` | 1 | neutraliser les tons moyens presque gris en ajustant le contraste de chaque canal (retire les dominantes des tons moyens ; les sujets très colorés ne comptent pas) ; `0` s'en tient aux plages de densité |
| `--color-space` | srgb | `srgb`, `adobe-rgb` ou `prophoto` : voir [Formats de sortie](output-formats.md#espaces-couleur) |

### Géométrie

| Option | Défaut | |
|---|---|---|
| `--crop auto\|none` | auto | recadrer chaque vue sur l'image : le porte-film et le film clair autour sont rognés (au plus 2,5 mm par côté). Sur un rouleau, les vues partagent une taille d'image, qui place les bords qu'une vue n'a pas trouvés |
| `--picture L,T,W,H` | | l'image réglée à la main au lieu de `--crop` : gauche, haut, largeur, hauteur en mm dans le scan redressé (un réglage de vue ; la vue Négatif de l'interface la dessine) |
| `--ratio` | free | les proportions de l'image, du grand côté au petit : un format de film (`135`, `645`, `6x6`, `6x7`, `4x5`…), `L:H` (`3:2`, `7:5`, `2.35:1`) ou un nombre ; tournées comme l'image, qui y est recadrée autour de son centre (trouvée ou réglée à la main) ; `free` la garde telle quelle. Une vue peut avoir les siennes, `free` compris |
| `--angle` | 0 | tourner l'image de quelques degrés, de -45 à 45, positif dans le sens des aiguilles d'une montre tel que le positif est vu (un horizon remis droit). L'image, trouvée ou réglée à la main, est prise dans le scan ainsi tourné, rétrécie autour de son centre jusqu'à ce qu'aucun coin ne montre ce qui est hors d'elle (le porte-film, ou au-delà du scan pour une image réglée à la main). D'ordinaire un réglage de vue |
| `--deskew auto\|none` | auto | redresser chaque vue avant le recadrage, d'après les bords de l'image sur le film clair (au plus 3° ; environ 1,5 s par vue) |
| `--rotate` | auto | sens horaire : `0`, `90`, `180`, `270` ou `auto`, un par vue, `N=angle` pour la vue N (voir plus haut) |
| `--mirror` | | retourner gauche-droite d'abord, pour un film numérisé côté émulsion vers le haut (le texte se lit à l'envers) |
| `--frame-size` | | le format du film : la taille de l'image pour le recadrage quand le rouleau a trop peu de vues pour la mesurer |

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
| `--dust` | | retrait des poussières en N&B (pas d'infrarouge sur le film argentique) |
| `--dust-size`, `--dust-strength` | 0.5 mm, 6 | plus grande poussière retirée, et seuil (plus haut en retire moins) |
| `--dust-uniformity` | 12 | une poussière doit ressortir de ce nombre d'écarts types sur ses abords, ce qui épargne les hautes lumières de l'image ; `0` le désactive |
| `--dust-warn <pour cent>` | 1.5 | signaler les vues dont la passe infrarouge trouve plus de défauts (rouleaux propres : 0,2–0,6 %) ; `0` le désactive |
| `--dust-warn-specks <par cm²>` | 15 | N&B avec `--dust` : signaler les vues avec plus de poussières (rouleaux propres : 5–11) ; `0` le désactive |

### Sortie

| Option | Défaut | |
|---|---|---|
| `--name <modèle>` | `{number}-{frame}` | le nom des positifs dans le dossier de sortie (voir [Noms](export.md#noms)) |
| `--export <recette>` | celles du rouleau, sinon celles par défaut | exporter par cette [recette](export.md#recettes), dans son dossier ; à répéter pour plusieurs |

Avec `-o` et sans `--export` seulement :

| Option | Défaut | |
|---|---|---|
| `--format tiff\|jpeg\|dng` | d'après `-o`, sinon tiff | format des positifs |
| `--output-depth 8\|16` | 16 | bits par échantillon d'un TIFF |
| `--compression lossless\|none` | lossless | TIFF et DNG compressés sans perte, ou non (voir [Compression](output-formats.md#compression)) |
| `--jpeg-quality` | 92 | qualité JPEG |
| `--resize <px>` | | le positif réduit à ce grand côté (jamais agrandi ; pas en DNG) |
| `--extra <format:px>` | | aussi une copie réduite, `jpeg` ou `tiff`, en `<positif>-<px>.<ext>` ; à répéter pour plusieurs |
| `--color-space` | srgb | voir plus haut |

| Option | Défaut | |
|---|---|---|
| `--settings <fichier>` | `plenka.toml` | le fichier de réglages du rouleau |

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
