# Recadrer, redresser et tourner

plenka redresse déjà chaque vue, la recadre sur son image et la tourne dans
le sens où l'appareil était tenu. Cette page est pour les cas où vous voulez
autre chose.

## Tourner une vue

Une vue est couchée ou à l'envers : <kbd>R</kbd> la tourne d'un quart de
tour à droite, <kbd>Maj</kbd>+<kbd>R</kbd> à gauche. C'est aussi dans le
menu du clic droit sur la vue. Les textes se lisent à l'envers ? Le film
était chargé émulsion vers le haut : cochez **Miroir** pour le rouleau
entier.

Comment la rotation automatique choisit, et comment la corriger en ligne de
commande :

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

## Recadrer à des proportions

**Recadrage** (<kbd>C</kbd>, ou **Recadrer la vue N…** dans les réglages
**Géométrie**) recadre sur le positif : la vue entière
est rendue, tournée comme elle le sera, avec le contour de l'image
par-dessus et un repère tracé dedans (les tiers, sauf si un autre est
choisi). Faites glisser
ses bords, ou le contour entier ; <kbd>Entrée</kbd>,
<kbd>Échap</kbd>, <kbd>C</kbd> ou **Terminé** termine.

![Recadrer sur le positif](images/crop.webp)
*Un carré (6x6) pris dans une vue 3:2.*

Le panneau latéral, à la place des réglages, tient l'image à des proportions :

- **Proportions** : un format de film (135, demi-format, XPan, 645, 6x6,
  6x7, 6x9, 4x5…), des proportions courantes (3:2, 4:3, 5:4, 1:1, 16:9,
  2:1), **Personnalisé…** pour n'importe quel L:H (7:5, 2.35:1), ou
  **libre**. Le format de vue du rouleau, s'il est réglé, vient en premier.
- Les proportions vont du grand côté au petit et suivent l'image : le même
  3:2 pour une vue en paysage ou en portrait. L'image, trouvée ou tracée, y
  est recadrée autour de son centre ; quand on la fait glisser, l'autre
  côté suit.
- Les proportions choisies sont celles de cette vue, comme son cadre et son
  angle : une vue d'un rouleau en 3:2 peut être en 6x6, ou **libre** :
  n'importe quelles proportions tracées à la main. **Ces proportions pour le
  rouleau** les donne à toutes les vues sans les leurs.
- **Tourner le cadre** : dans l'autre sens, portrait pour paysage (une image
  verticale prise dans une vue horizontale).

Sous le contour, sa taille en mm et ses proportions (`1.50:1 ~3:2`, les
proportions courantes dont elle est proche).

**Repère** choisit ce qui est tracé dans le contour : la règle des tiers,
les lignes du nombre d'or, la spirale d'or (**Tourner la spirale**, ou
<kbd>Maj</kbd>+<kbd>O</kbd>, l'enroule vers un autre coin), les diagonales,
une grille, ou aucun repère. <kbd>O</kbd> passe au suivant. Le choix est
gardé d'une fois sur l'autre.

En ligne de commande : `--ratio 6x6`, `--ratio 3:2`.

## Mettre un horizon de niveau

Un horizon qui penche, un mur qui bascule : l'image peut être tournée de
quelques degrés (jusqu'à 45° d'un côté ou de l'autre ; le menu de la vue la
tourne par quarts de tour). Avec l'outil Recadrage :

- glissez en dehors du contour : l'image tourne autour de lui aussitôt, une
  grille fine par-dessus pendant le geste ; avec <kbd>Maj</kbd>, par
  demi-degrés ;
- **Tracer l'horizon**, puis tracez une ligne le long de ce qui devrait être
  horizontal (un horizon) ou vertical (un mur) ; ou <kbd>Ctrl</kbd>+glisser,
  sans prendre l'outil. L'image est tournée pour que la ligne soit
  horizontale ou verticale, selon ce dont elle est le plus proche ;
- **Angle** dans le panneau latéral, au centième de degré.

Le contour garde ses proportions et rétrécit juste assez pour qu'aucun coin
ne montre ce qui est hors de l'image : le porte-film et le bord du film, ou,
pour une image tracée à la main, ce qui est au-delà du scan. L'angle est
celui de la vue (`angle`, aussi sous **Géométrie** dans les réglages, où le
rouleau peut avoir le sien) ; **Réinitialiser le recadrage** le retire avec
l'image.

![L'image tournée](images/crop-turned.webp)
*Un horizon penché mis de niveau en tournant l'image de 3,6°, la spirale d'or par-dessus : le contour rétrécit pour rester dans l'image.*

## Redresser un bâtiment

Un appareil pointé vers le haut fait pencher les murs l'un vers l'autre ; de
côté, une façade rapetisse vers un bout. Dans la section **Perspective** du
panneau de recadrage (<kbd>C</kbd>), ces lignes redeviennent parallèles,
comme si l'appareil avait été tenu droit :

- **Redresser tout seul** se fie aux lignes droites de l'image, verticales et
  horizontales ; avec un horizon seul, il met l'image de niveau.
- **Verticales seules** redresse les verticales, elles seules, même si la
  correction est forte. À prendre pour une façade vue de côté : le premier ne sait pas où est le haut, et peut redresser ses horizontales.
- **Tracer des lignes** (<kbd>P</kbd>) : jusqu'à quatre lignes le long de ce qui
  devrait être vertical ou horizontal, les arêtes d'un mur ou d'une fenêtre.
  Une seule est redressée ; deux de même direction sont rendues parallèles ;
  deux de chaque donnent aussi la focale de l'objectif. Faites glisser une
  extrémité pour corriger une ligne ; cliquez une ligne, puis
  <kbd>Suppr</kbd>, pour l'enlever. <kbd>Échap</kbd> pose l'outil.
- **Verticale** et **Horizontale**, en degrés, pour ajuster le résultat ou
  tout faire à l'œil.
- **Étirement** rend l'image plus haute, ou plus large : une forte
  correction peut fausser ses proportions.

![Des lignes tracées sur une église](images/perspective.webp)
*Deux lignes tracées, sur l'arête de la tour et sur une fenêtre : elles sont maintenant verticales, et l'église aussi. Assombri, ce que la correction perd.*

Plus une image est corrigée, plus ses coins sont coupés. Le contour se
déplace autant qu'il rétrécit pour en garder le plus possible ; celui que
vous avez réglé à la main garde son centre.

Quand **Redresser tout seul** ne fait rien, le panneau dit pourquoi : trop peu de lignes
droites, des lignes qui penchent dans des sens différents (des arbres, des
gens), ou une correction de plus de 15°, qui couperait trop pour être faite
sans qu'on le demande : essayez **Verticales seules**, ou
**Tracer des lignes**.

Tout cela est propre à la vue, et **Réinitialiser la perspective** le retire
avec ses lignes, et l'angle qu'elles (ou **Redresser tout seul**) ont donné. Les fichiers DNG y ont droit
aussi, comme au recadrage.

Pour un rouleau entier, `perspective = "auto"` dans `plenka.toml`, ou
`--perspective auto` en ligne de commande, regarde chaque vue séparément.
C'est désactivé par défaut : regardez les images ensuite. Les options sont
dans [Convertir](converting.md#géométrie).

## Voir où est tombé le recadrage automatique

**Négatif** (<kbd>N</kbd>) montre le négatif tel que numérisé et redressé,
la place de l'image entourée et le reste assombri : où le recadrage
automatique est tombé. **Positif** revient.

Cette vue ne fait que montrer. Pour régler l'image à la main, prenez l'outil
**Recadrage** (<kbd>C</kbd>) : il revient au positif, avec le
[contour à faire glisser](#recadrer-à-des-proportions). Ce que vous tracez est
enregistré comme réglage `picture` de la vue et remplace le recadrage
automatique ; **Réinitialiser le recadrage** (dans le panneau latéral) revient
à l'automatique.

![La vue Négatif](images/negative.webp)
*La vue Négatif : le contour est l'image que le recadrage garde.*
