# La vue d'une image

Double-cliquez sur une vue (ou <kbd>Entrée</kbd>) pour la voir en grand :
le positif tel que l'export l'écrit. <kbd>Échap</kbd> ou **Table
lumineuse** revient.

![La vue d'une image](images/5-frame.png)
*La vue en grand : le positif, et les réglages de la vue à côté (capture en anglais).*

La vue est lue et nettoyée une fois, puis rendue à la taille que montre le
zoom (en pleine taille de près, une fois le pointeur relâché) : un réglage
changé ici se voit en une fraction de seconde. Chaque étape du rendu est
gardée : un réglage déplacé ne refait que les étapes à partir de la sienne
(la netteté seule, par exemple). De près en pleine taille, seule la partie
vue est rendue, le reste au fil des déplacements : sur un grand scan (4x5),
cela épargne quelques secondes à chaque fois, avec exactement les pixels
qu'écrit l'export. Les aperçus des autres vues sont rendus une fois qu'elle
est affichée.

Sous la vue, le **bandeau de film** montre les vues du rouleau, avec les
mêmes marques que la table lumineuse (**propre**, **poussiéreuse**, **floue ?**) :
un clic en montre une autre à la place, un clic droit ouvre le même menu
que sur la table lumineuse. Il suit la vue affichée. **Bandeau de film**
dans la barre (ou <kbd>B</kbd>) le masque, pour une vue plus grande ;
<kbd>Tab</kbd> masque aussi le panneau latéral, et <kbd>F11</kbd> met la
fenêtre en plein écran.

La vue règle **cette vue** : l'ouvrir fait passer les réglages à ceux de
la vue, et l'étiquette à côté du numéro de la vue dans la barre le dit
(**réglage de cette vue**, en couleur). Cliquez-la, ou appuyez sur
<kbd>V</kbd>, pour régler le rouleau entier d'ici (**réglage du rouleau
entier**) ; de retour sur la table lumineuse, les réglages sont de
nouveau ceux du rouleau.

## Se déplacer

| | |
|---|---|
| molette | zoomer autour du pointeur |
| glisser, ou <kbd>Espace</kbd>+glisser | déplacer l'image |
| double-clic, **100%**, <kbd>1</kbd> | un pixel de l'image par pixel de l'écran |
| **Ajuster**, <kbd>F</kbd> | l'image entière |
| <kbd>+</kbd> <kbd>-</kbd> | zoomer, dézoomer |
| <kbd>Gauche</kbd> <kbd>Droite</kbd>, **‹** **›** | vue précédente, suivante |
| un clic dans le bandeau de film | cette vue |

## Comparer

**Comparer** (<kbd>C</kbd>) montre avant et après : à gauche la vue telle
qu'elle était avant le premier changement depuis son affichage, à droite
telle qu'elle est maintenant, au même zoom. Faites glisser la ligne entre
les deux.

![Avant et après](images/6b-compare.png)
*Comparer : le contraste relevé, avant à gauche, après à droite (capture en anglais).*

**Prendre comme avant** fait de la vue telle qu'elle est maintenant le
nouvel « avant ». Une autre vue recommence.

## Anneau : la couleur à l'œil

**Anneau** (<kbd>G</kbd>) montre la vue au milieu, entourée de six
variantes : plus rouge, plus jaune, plus vert, plus cyan, plus bleu, plus
magenta. Cliquez celle qui convient : sa couleur devient celle de la vue,
et l'anneau recommence autour d'elle. Cliquez jusqu'à ce que le milieu
soit juste.

![L'anneau](images/15-fr-ring.png)
*L'anneau : la vue au milieu, marquée **Actuelle** (sa balance dans sa bulle d'aide).*

- **Couleur**, **Ton** et **pas** sont sur une seconde ligne sous la
  barre. **pas** choisit de combien un clic déplace la couleur : 0,05, 0,1 ou
  0,2 diaph.
- Chaque pas garde la luminosité : ce qu'un canal gagne, les autres le
  perdent. Deux clics opposés (plus bleu, puis plus jaune) s'annulent.
- Un clic règle **Balance** : celle du rouleau entier, ou celle de la vue
  quand **Vue N** est choisi dans les réglages ou que la vue a sa propre
  balance.

**Ton** montre huit variantes à la place : plus clair en haut, plus
sombre en bas, moins contrasté à gauche, plus à droite. Son **pas** (0,1,
0,2 ou 0,4) déplace l'exposition d'autant de diaphs et le contraste
d'autant. Un clic règle **Exposition** et **Contraste** de la même façon,
celles du rouleau ou de la vue ; l'exposition automatique du rouleau
devient alors une exposition réglée. **Couleur** revient aux six couleurs.

![L'anneau en ton](images/16-fr-ring-tone.png)
*L'anneau en ton : l'exposition en haut et en bas, le contraste à gauche et à droite.*

## Points noir et blanc : la pipette

Les points noir et blanc d'un négatif (dans le groupe **Ton** des réglages)
sont **auto** par défaut : mesurés sur le rouleau, une petite part de ses
pixels écrêtée (**Écrêtage noir %**, **Écrêtage blanc %**). Décochez
**auto** pour les régler : les valeurs mesurées restent, en densités du
film au-dessus de son support (R, G, B en couleur), et peuvent être
glissées. Le curseur au-dessus d'elles déplace tous les canaux d'autant
(leur équilibre, la couleur qu'une pipette a rendue neutre, reste), comme
la molette au-dessus de lui et <kbd>Page préc.</kbd>/<kbd>Page suiv.</kbd>
une fois son nom cliqué ; déplacé en **auto**, il règle le point.

**Pipette** prend la pipette : la vue s'ouvre sur le positif (la vue
choisie, sinon la première) et attend un clic. Cliquez ce qui doit être
noir (une ombre profonde), ou blanc (une lumière sans détail, un mur
blanc) : les densités du film à cet endroit, sur 0,3 mm, deviennent le
point, du rouleau entier ou de la vue quand **Vue N** est choisi. Sur un
film couleur, le point est aussi rendu neutre : un mur gris pris comme
blanc sort sans dominante. <kbd>Échap</kbd> repose la pipette.

Un point blanc réglé est blanc : l'exposition automatique vaut alors 0 (le
point pris juste sous le blanc, l'épaule au-dessus). **Exposition** le
déplace encore.

![La courbe et la pipette](images/18-fr-curve-pick.png)
*Une courbe sur le rouleau, son histogramme derrière ; la pipette attend un clic sur ce qui doit être noir.*

## La courbe

**Courbe** (dans **Ton**) change les niveaux de gris du positif : en
travers, le niveau tel qu'il était ; en hauteur, tel qu'il devient ;
l'histogramme du rouleau (ou de la vue) derrière. Cliquez pour ajouter un
point, faites-le glisser ; double-cliquez ou cliquez droit sur un point
pour l'enlever. Les extrémités montent et descendent : relevez celle de
gauche pour des noirs gris, baissez celle de droite pour des blancs plus
ternes. Un S (un point baissé dans les ombres, un relevé dans les hautes
lumières) donne plus de contraste. Elle agit sur la luminance : les
couleurs gardent leur teinte, et une couleur vive est retenue plutôt
qu'écrêtée. La flèche ronde au bout de sa ligne l'enlève. Le graphique
est aussi large que le panneau ; **Préréglage** et **Enregistrer…** sont
dessous.

**Préréglage** part d'une courbe classique : Linéaire, Contraste faible,
Contraste moyen, Contraste fort, Mat (noirs gris, blancs plus ternes), Plus
clair, Plus sombre, Ombres ouvertes ; puis les vôtres. Il montre laquelle
est la courbe, ou « personnalisée » une fois déplacée. **Enregistrer…**
garde la courbe sous un nom à vous, pour tous les rouleaux ; **Retirer**
oublie celle affichée. Vos courbes sont gardées dans votre dossier de
configuration (`curves.toml` à côté de `recipes.toml`, voir
[Exporter](export.md)) ; un rouleau garde les points de celle choisie, pas
son nom, et se rend donc de même sur un autre ordinateur.

![Les courbes au choix](images/19-fr-curve-presets.png)
*Les courbes classiques, puis celles de l'utilisateur.*

## Négatif : le recadrage à la main

**Négatif** (<kbd>N</kbd>) montre le négatif tel que numérisé et redressé,
la place de l'image entourée et le reste assombri : où le recadrage
automatique est tombé. **Positif** revient.

![La vue Négatif](images/7-negative.png)
*La vue Négatif : le contour est l'image que le recadrage garde (capture en anglais).*

Faites glisser les bords du contour, ou le contour entier, pour régler
l'image de la vue à la main. Elle est enregistrée comme réglage `picture`
de la vue et remplace le recadrage automatique ; **Réinitialiser le
recadrage** (dans la barre de recadrage, ou dans les réglages de la vue)
revient à l'automatique. Glissez en dehors du contour pour tourner l'image
([plus bas](#tourner-limage)) ; <kbd>Espace</kbd>+glisser, ou le bouton
droit, déplace l'image.

## Recadrer : sur le positif, à des proportions

**Recadrer** (<kbd>K</kbd>) recadre plutôt sur le positif : la vue entière
est rendue, tournée comme elle le sera, avec le contour de l'image
par-dessus et un repère tracé dedans (les tiers, sauf si un autre est
choisi). C'est le même contour que sur le
négatif, qui se fait glisser de la même façon ; <kbd>Échap</kbd> ou
<kbd>K</kbd> termine.

![Recadrer sur le positif](images/17-fr-crop.png)
*Recadrer sur le positif : un carré (6x6) pris dans une vue 3:2.*

La barre de recadrage, au-dessus de la vue dans les deux cas, tient l'image
à des proportions :

- **Proportions** : un format de film (135, demi-format, XPan, 645, 6x6,
  6x7, 6x9, 4x5…), des proportions courantes (3:2, 4:3, 5:4, 1:1, 16:9,
  2:1), **Personnalisé…** pour n'importe quel L:H (7:5, 2.35:1), ou
  **libre**. Le format de vue du rouleau, s'il est réglé, vient en premier.
- Les proportions vont du grand côté au petit et suivent l'image : le même
  3:2 pour une vue en paysage ou en portrait. L'image, trouvée ou tracée, y
  est recadrée autour de son centre ; quand on la fait glisser, l'autre
  côté suit.
- **Pour le rouleau** ou **Pour cette vue** : les proportions du rouleau,
  pour chaque vue sans les siennes, ou celles de cette vue seule. Une vue
  d'un rouleau en 3:2 peut être en 6x6, ou **libre** : n'importe quelles
  proportions tracées à la main.
- **Tourner** : l'image dans l'autre sens, portrait pour paysage (une image
  verticale prise dans une vue horizontale).

Sous le contour, sa taille en mm et ses proportions (`1.50:1 ~3:2`, les
proportions courantes dont elle est proche).

**Repère** choisit ce qui est tracé dans le contour : la règle des tiers,
les lignes du nombre d'or, la spirale d'or (**Tourner la spirale**, ou
<kbd>Maj</kbd>+<kbd>O</kbd>, l'enroule vers un autre coin), les diagonales,
une grille, ou aucun repère. <kbd>O</kbd> passe au suivant. Le choix est
gardé d'une fois sur l'autre.

## Tourner l'image

Un horizon qui penche, un mur qui bascule : l'image peut être tournée de
quelques degrés (jusqu'à 45° d'un côté ou de l'autre ; le menu de la vue la
tourne par quarts de tour). Dans la vue Négatif et en recadrant sur le
positif :

- glissez en dehors du contour : l'image tourne autour de lui aussitôt, une
  grille fine par-dessus pendant le geste ; avec <kbd>Maj</kbd>, par
  demi-degrés ;
- **Niveau**, puis tracez une ligne le long de ce qui devrait être
  horizontal (un horizon) ou vertical (un mur) ; ou <kbd>Ctrl</kbd>+glisser,
  sans prendre l'outil. L'image est tournée pour que la ligne soit
  horizontale ou verticale, selon ce dont elle est le plus proche ;
- **Angle** dans la barre de recadrage, au centième de degré.

Le contour garde ses proportions et rétrécit juste assez pour qu'aucun coin
ne montre ce qui est hors de l'image : le porte-film et le bord du film, ou,
pour une image tracée à la main, ce qui est au-delà du scan. L'angle est
celui de la vue (`angle`, aussi sous **Géométrie** dans les réglages, où le
rouleau peut avoir le sien) ; **Réinitialiser le recadrage** le retire avec
l'image.

![L'image tournée](images/21-fr-crop-turned.png)
*Tournée de 3° : le contour rétréci pour rester dans l'image, la spirale d'or dedans.*

## Le fond

Les images sont montrées sur un passe-partout gris moyen, les 18 % d'une
charte grise, une marge autour de chacune (le reste de la fenêtre suit le
thème) :
sur du blanc une image paraît plus sombre et plus terne, sur du noir plus
claire et plus contrastée, qu'elle ne le sera sur papier ou sur un autre
écran. Les trois carrés à droite de la barre du haut, ou <kbd>J</kbd>, la
montrent sur du noir ou du blanc, pour voir ce qu'elle y donnera. La table
lumineuse, le bandeau de film et la vue d'une image partagent ce choix, qui
est gardé d'une fois sur l'autre.
