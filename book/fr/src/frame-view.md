# La vue d'une image

Double-cliquez sur une vue (ou <kbd>Entrée</kbd>, ou **Vue** dans la colonne de
gauche : la vue sélectionnée, sinon la dernière regardée) pour la voir en grand :
le positif tel que l'export l'écrit. <kbd>Échap</kbd> ou **Planche** ramène à la planche.

![La vue d'une image](images/frame.webp)
*Le positif, le bandeau de film dessous, et les réglages de la vue à côté.*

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
mêmes marques que la planche (réglages propres, **poussiéreuse**, **floue ?**) :
un clic en montre une autre à la place, un clic droit ouvre le même menu
que sur la planche. Il suit la vue affichée. **Bandeau de film**
dans le menu **Afficher** (ou <kbd>F6</kbd>) le masque, pour une vue plus grande ;
<kbd>F7</kbd> masque aussi le panneau latéral, et <kbd>F11</kbd> met la
fenêtre en plein écran.

Les réglages sont alors ceux de **cette vue seule**, et le panneau passe en
ambre. Pour changer ce que toutes partagent, revenez à la planche et
[ne sélectionnez aucune vue](settings-panel.md#les-réglages-du-rouleau-et-ceux-dune-vue).

## Les outils

Dans la colonne de gauche, sous **Vue**, chacun avec sa touche. Depuis la planche
aussi : la vue sélectionnée s'ouvre, l'outil en main.

| | |
|---|---|
| **Recadrer** (<kbd>C</kbd>) | [recadrer à des proportions, tourner, mettre de niveau](crop.md#recadrer-à-des-proportions), [redresser un bâtiment](crop.md#redresser-un-bâtiment) |
| **Masques** (<kbd>M</kbd>) | [éclaircir ou assombrir une partie de l'image](masks.md) |
| **Retoucher** (<kbd>S</kbd>) | [couvrir une poussière, un poil ou une rayure à la main](retouch.md) |
| **Tirage** (<kbd>T</kbd>) | [la pose en stops, le grade du papier, les bandes d'essai](darkroom.md) |
| **Variantes** (<kbd>G</kbd>) | la vue parmi des variantes de sa [couleur](color.md#une-dominante--lanneau) ou de son [ton](tone.md#à-lœil--lanneau) |

Ce dont un outil a besoin (les proportions du recadrage, les masques, les
traits, le tirage) prend la place des réglages dans le panneau tant qu'il est en main.
**Terminé**, <kbd>Entrée</kbd> ou une autre étape le pose et garde ce
qu'il a fait.
Avec **Variantes**, la variante cliquée devient le réglage de la vue. Depuis le
négatif, chacun ramène au positif.

## La barre

| | |
|---|---|
| **‹** **›** | la vue précédente, la suivante |
| **Positif**, **Négatif** (<kbd>N</kbd>), **Avant/après** (<kbd>A</kbd>) | l'image, le scan avec [la place du recadrage](crop.md#voir-où-est-tombé-le-recadrage-automatique), ou [les deux côtés de vos changements](#comparer) |
| **Entière**, **100%** | la vue entière, ou un pixel pour un pixel |
| **Afficher** | ce qu'on voit avec l'image, chacun avec sa touche : |
| – **Bandeau de film** (<kbd>F6</kbd>) | les vues du rouleau |
| – **Écrêtage** (<kbd>J</kbd>) | [là où l'image est écrêtée](#écrêtage-et-valeurs) |
| – **Poussières** (<kbd>D</kbd>) | [ce que le nettoyage infrarouge répare](dust.md#voir-ce-qui-est-réparé) |
| – **Fond** (<kbd>F9</kbd>) | [gris, noir ou blanc](#le-fond) |
| – **Comparer à partir d'ici** | [un nouvel « avant »](#comparer) |
| les icônes (**Actions** dans une petite fenêtre) | tourner, mettre en miroir, réinitialiser, écarter ou supprimer la vue, comme sur la [planche](light-table.md#plusieurs-vues-à-la-fois) |

La [pipette](tone.md#points-noir-et-blanc--la-pipette) s'utilise ici aussi.

## Se déplacer

| | |
|---|---|
| molette | zoomer autour du pointeur |
| glisser, ou <kbd>Espace</kbd>+glisser | déplacer l'image |
| double-clic, **100%**, <kbd>Z</kbd> | un pixel de l'image par pixel de l'écran |
| **Entière**, <kbd>F</kbd> | l'image entière |
| <kbd>+</kbd> <kbd>-</kbd> | zoomer, dézoomer |
| <kbd>Gauche</kbd> <kbd>Droite</kbd>, **‹** **›** | vue précédente, suivante |
| un clic dans le bandeau de film | cette vue |

## Écrêtage et valeurs

**Écrêtage** (menu **Afficher**, <kbd>J</kbd>), ou un clic sur un coin du bas de l'histogramme,
colore ce qui est perdu : en rouge là où un canal est à son blanc, en bleu là où
un canal est à son noir. Une couleur saturée peut être écrêtée dans un seul canal
et rester juste à l'œil ; de grandes plages sur un visage ou un ciel, non.
L'« avant » d'une comparaison est montré sans ces marques.

Le pointeur sur l'image, le coin en bas à gauche donne les valeurs à cet endroit,
en moyenne sur 0,3 mm de film : celles du positif, de 0 à 255, et les densités du
film. Sur un négatif, elles sont comptées au-dessus de la base du film, comme dans les
[points noir et blanc](tone.md#points-noir-et-blanc--la-pipette).

## Avant et après {#comparer}

**Avant/après** (<kbd>A</kbd>) montre les deux : à gauche la vue telle
qu'elle était avant le premier changement depuis son affichage, à droite
telle qu'elle est maintenant, au même zoom. Faites glisser la ligne entre
les deux.

![Avant et après](images/compare.webp)
*Le contraste relevé : avant à gauche, après à droite.*

**Comparer à partir d'ici**, dans le menu **Afficher**, fait de la vue telle qu'elle est maintenant le
nouvel « avant ». Avec une autre vue, la comparaison recommence.

<kbd>A</kbd> tenue montre la vue d'avant les changements, seule, jusqu'à ce que
la touche soit relâchée ; les masques et la retouche restent en main.

## Le fond

Les images sont montrées sur un passe-partout gris moyen, les 18 % d'une
charte grise, une marge autour de chacune (le reste de la fenêtre suit le
thème) :
sur du blanc une image paraît plus sombre et plus terne, sur du noir plus
claire et plus contrastée, qu'elle ne le sera sur papier ou sur un autre
écran. Les trois carrés du menu **Afficher**, ou <kbd>F9</kbd>, la
montrent sur du noir ou du blanc, pour voir ce qu'elle y donnera. La planche, le bandeau de film et la vue d'une image partagent ce choix, qui
est gardé d'une fois sur l'autre.
