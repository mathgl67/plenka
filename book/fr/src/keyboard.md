# Clavier et souris

Quelques touches font l'essentiel du travail sur un rouleau ; <kbd>F1</kbd>
ouvre une fenêtre qui les montre et [les change](#changer-une-touche). Elles agissent sauf
pendant la saisie d'un texte. Une
lettre est celle que porte la touche ; <kbd>1</kbd> à <kbd>5</kbd> sont les
touches à cette place, sans <kbd>Maj</kbd> en AZERTY aussi. Les tableaux plus bas donnent les
touches d'origine de plenka. Sur un Mac, <kbd>Ctrl</kbd> est <kbd>Cmd</kbd>.

## Chercher une action

<kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>P</kbd> ouvre la liste de toutes les actions : tapez un mot
de son nom, « recadrer » ou « tourner », et <kbd>Entrée</kbd> la fait. Sa touche est montrée à
droite, pour l'apprendre au passage.

- <kbd>Haut</kbd> et <kbd>Bas</kbd> en choisissent une autre ; <kbd>Échap</kbd> ferme la liste.
- Sans rien taper, les dernières actions faites viennent d'abord, puis celles de l'écran ou de
  l'outil en main. <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>P</kbd> puis <kbd>Entrée</kbd> refait
  donc la dernière. Exporter, numériser, éjecter le porte-film, recalculer le rouleau et
  supprimer des vues n'y reviennent jamais.
- Une action impossible pour l'instant vient en dernier, en gris : la ligne du bas dit pourquoi.

## Changer une touche

Appuyez sur <kbd>F1</kbd>, ou sur **?** au pied de la colonne de gauche, puis **Clavier et
souris**.

![La fenêtre des touches](images/help.webp)
*F1 : ce qu'on peut faire sur cet écran, et ses touches.*

La fenêtre s'ouvre sur ce qu'on peut faire là où vous êtes. Tapez une action ou une touche pour
la trouver, ou choisissez une catégorie à gauche.

1. Cliquez sur la touche de l'action.
2. Appuyez sur la nouvelle. Elle est enregistrée aussitôt, pour tous les rouleaux.

- **+**, sur la ligne pointée, donne une touche de plus à l'action ; la croix en retire une.
- Si une autre action a cette touche, **Remplacer** la lui prend, **Annuler** les laisse toutes
  deux comme avant.
- <kbd>Échap</kbd>, <kbd>Tab</kbd> et <kbd>Espace</kbd> ne peuvent pas être données, ni les
  touches qui copient, coupent et collent.
- Pendant la saisie d'un texte, seules agissent les touches avec <kbd>Ctrl</kbd>, et
  <kbd>F1</kbd> et ses voisines : une action à qui vous donnez une lettre attend la fin de la
  saisie.

Pour revenir en arrière :

- **Annuler**, au pied, ou <kbd>Ctrl</kbd>+<kbd>Z</kbd> : le dernier changement.
- Le point devant une action : ses touches d'origine. **Changées** montre celles qui en ont un.
- **Tout remettre à défaut…** : toutes les actions, après une question.

Vos touches sont dans [`keys.toml`](files.md#keystoml--vos-touches).

## Partout

| Touche | Fait |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>O</kbd> | ouvrir un rouleau |
| <kbd>Ctrl</kbd>+<kbd>S</kbd> | enregistrer maintenant ; les réglages le sont aussi tout seuls, après chaque changement |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd>, <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>Z</kbd> (ou <kbd>Ctrl</kbd>+<kbd>Y</kbd>) | annuler, rétablir |
| <kbd>Ctrl</kbd>+<kbd>1</kbd>, <kbd>Ctrl</kbd>+<kbd>2</kbd>, <kbd>Ctrl</kbd>+<kbd>3</kbd>, <kbd>Ctrl</kbd>+<kbd>4</kbd>, <kbd>Ctrl</kbd>+<kbd>5</kbd> | les étapes de la colonne de gauche : Numériser, Planche, Vue, Infos, Exporter, même en cours de saisie ; Infos est prêt à la saisie dans son premier champ |
| <kbd>Ctrl</kbd>+<kbd>E</kbd> | Exporter ; pressé à nouveau, lancer l'export |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> | la planche, depuis n'importe quel écran, même en cours de saisie |
| <kbd>F7</kbd>, <kbd>F8</kbd> | montrer ou masquer le panneau latéral, l'histogramme |
| <kbd>F9</kbd> | le fond des images : gris moyen, noir, blanc |
| <kbd>F11</kbd>, <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>F</kbd> | la fenêtre en plein écran, ou non |
| <kbd>Ctrl</kbd>+<kbd>+</kbd>, <kbd>Ctrl</kbd>+<kbd>-</kbd>, <kbd>Ctrl</kbd>+<kbd>0</kbd> | une interface plus grande, plus petite ; retour à 100 % |
| <kbd>Tab</kbd>, <kbd>Maj</kbd>+<kbd>Tab</kbd> | le contrôle suivant, précédent, entouré ; il prend <kbd>Espace</kbd> et <kbd>Entrée</kbd> (un clic) et les flèches, jusqu'à <kbd>Échap</kbd> : les autres touches font ce qui est dit ici |
| <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>P</kbd> | [chercher une action](#chercher-une-action) par son nom |
| <kbd>F1</kbd>, <kbd>?</kbd> | les touches, et les changer |

## Les vues

| Touche | Fait |
|---|---|
| <kbd>Gauche</kbd> <kbd>Droite</kbd> <kbd>Début</kbd> <kbd>Fin</kbd> | vue précédente, suivante, première, dernière |
| <kbd>R</kbd>, <kbd>Maj</kbd>+<kbd>R</kbd> | tourner les vues sélectionnées d'un quart de tour à droite, à gauche |
| <kbd>H</kbd> | mettre en miroir les vues sélectionnées, ou l'annuler |
| <kbd>X</kbd> | écarter les vues sélectionnées, ou les reprendre |
| <kbd>Ctrl</kbd>+<kbd>C</kbd>, <kbd>Ctrl</kbd>+<kbd>V</kbd> | copier les réglages propres de la vue, les coller sur les vues sélectionnées |
| <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>R</kbd> | les vues sélectionnées reviennent aux réglages du rouleau |
| <kbd>Suppr</kbd>, <kbd>Ctrl</kbd>+<kbd>Retour arrière</kbd> | supprimer les vues sélectionnées : leurs scans à la corbeille, après confirmation |

## La planche

| Touche | Fait |
|---|---|
| <kbd>Haut</kbd> <kbd>Bas</kbd> | la vue au-dessus, en dessous |
| <kbd>Entrée</kbd> | la vue en grand |
| <kbd>+</kbd> <kbd>-</kbd> | agrandir ou réduire les vues |
| <kbd>Ctrl</kbd>+<kbd>A</kbd> | sélectionner toutes les vues |
| <kbd>Ctrl</kbd>+clic, <kbd>Maj</kbd>+clic | ajouter une vue à la sélection ou l'en retirer ; sélectionner toutes celles jusqu'à elle |
| <kbd>Maj</kbd>+<kbd>Gauche</kbd>, <kbd>Maj</kbd>+<kbd>Droite</kbd>, <kbd>Maj</kbd>+<kbd>Haut</kbd>, <kbd>Maj</kbd>+<kbd>Bas</kbd>, <kbd>Maj</kbd>+<kbd>Début</kbd>, <kbd>Maj</kbd>+<kbd>Fin</kbd> | étendre la sélection |
| <kbd>Échap</kbd> | arrêter la mesure et les rendus en cours ; sinon revenir à une seule vue sélectionnée, puis à aucune |

## Les réglages

| Touche | Fait |
|---|---|
| <kbd>1</kbd> <kbd>2</kbd> <kbd>3</kbd> <kbd>4</kbd> <kbd>5</kbd> | rendre actif l'exposition, le contraste, le point noir, le point blanc ou la saturation (ou cliquer sur le nom d'un réglage) |
| <kbd>Haut</kbd> <kbd>Bas</kbd> | dans la vue en grand : changer le réglage actif d'un pas (<kbd>Maj</kbd>+<kbd>Haut</kbd>, <kbd>Maj</kbd>+<kbd>Bas</kbd> : un cinquième de pas) |
| <kbd>Alt</kbd>+<kbd>Haut</kbd>, <kbd>Alt</kbd>+<kbd>Bas</kbd> | de même, aussi sur la planche ; ou <kbd>Page préc.</kbd> <kbd>Page suiv.</kbd>. Un cinquième de pas : <kbd>Alt</kbd>+<kbd>Maj</kbd>+<kbd>Haut</kbd>, <kbd>Alt</kbd>+<kbd>Maj</kbd>+<kbd>Bas</kbd>, <kbd>Maj</kbd>+<kbd>Page préc.</kbd>, <kbd>Maj</kbd>+<kbd>Page suiv.</kbd> |
| <kbd>Alt</kbd>+<kbd>Gauche</kbd>, <kbd>Alt</kbd>+<kbd>Droite</kbd> | le réglage actif précédent, suivant, dans l'ordre du panneau |
| <kbd>Retour arrière</kbd> | le réglage actif à sa valeur par défaut (celui d'une vue : à celle du rouleau) |
| <kbd>I</kbd> | la pipette : du point noir ; à nouveau : du point blanc, puis d'un gris (diapositives : le gris seul ; N&B : pas de gris) |

## La vue en grand

| Touche | Fait |
|---|---|
| <kbd>C</kbd> | [recadrer](crop.md#recadrer-à-des-proportions) sur le positif ; cet outil et les quatre suivants, depuis la planche aussi |
| <kbd>M</kbd> | [les masques](masks.md) : une partie de l'image plus claire ou plus sombre |
| <kbd>S</kbd> | [la retouche](retouch.md), le tampon : une poussière, un poil, une rayure |
| <kbd>T</kbd> | [le tirage](darkroom.md) : la pose en stops, le grade du papier, les bandes d'essai |
| <kbd>G</kbd> | les variantes : la vue parmi d'autres de sa couleur ou de son ton |
| <kbd>N</kbd> | le négatif et la place de l'image |
| <kbd>A</kbd> | avant et après côte à côte ; tenue : l'image avant les changements, jusqu'à ce que la touche soit relâchée |
| <kbd>Z</kbd> | 100 %, ou l'image entière |
| <kbd>F</kbd> | l'image entière |
| <kbd>+</kbd> <kbd>-</kbd> | zoomer, dézoomer |
| <kbd>J</kbd> | montrer ou masquer là où l'image est écrêtée |
| <kbd>D</kbd> | montrer ou masquer ce que le nettoyage infrarouge répare |
| <kbd>F6</kbd> | montrer ou masquer le bandeau de film |
| <kbd>Entrée</kbd>, <kbd>Échap</kbd> | quitter l'outil en main ; puis revenir à la planche |

Dans un outil :

| Touche | Fait |
|---|---|
| <kbd>O</kbd> | recadrage : le repère suivant (tiers, nombre d'or, spirale, diagonales, grille, aucun), <kbd>Maj</kbd>+<kbd>O</kbd> tourne la spirale ; masques : celui choisi en rouge ; retouche : les contours |
| <kbd>[</kbd> <kbd>]</kbd>, <kbd>Maj</kbd>+molette | un pinceau ou un trait plus petit, plus grand |
| <kbd>Haut</kbd>, <kbd>Bas</kbd> | tirage : un pas de pose en moins, plus clair ; un pas en plus, plus sombre |
| <kbd>Page préc.</kbd>, <kbd>Page suiv.</kbd> | tirage : un demi-grade plus dur, plus doux (noir et blanc) |
| <kbd>X</kbd> | retouche : une autre source |
| <kbd>P</kbd> | recadrage : [les lignes de la perspective](crop.md#redresser-un-bâtiment), tracées le long de ce qui devrait être vertical ou horizontal |
| <kbd>Suppr</kbd>, <kbd>Retour arrière</kbd> | supprimer le masque, la retouche ou la ligne choisis |
| <kbd>Ctrl</kbd>+<kbd>C</kbd>, <kbd>Ctrl</kbd>+<kbd>V</kbd> | masques : les copier, les coller sur les vues sélectionnées |
| glisser hors du contour | recadrage : tourner l'image ; avec <kbd>Maj</kbd>, par demi-degrés |
| <kbd>Ctrl</kbd>+glisser | recadrage : tracer une ligne qui devrait être horizontale ou verticale, l'image est tournée pour qu'elle le soit ; avec un pinceau : gommer |

## Numérisation

| Touche | Fait |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>P</kbd> | l'écran Numériser ; pressé à nouveau, l'aperçu du porte-film |
| <kbd>Ctrl</kbd>+<kbd>Entrée</kbd> | sur cet écran : numériser les vues de l'aperçu ; le rouleau revient sur la planche avec la première |
| <kbd>R</kbd>, <kbd>Maj</kbd>+<kbd>R</kbd> | sur cet écran : tourner l'aperçu à droite, à gauche, à l'écran seulement |
| <kbd>Suppr</kbd> (ou <kbd>Retour arrière</kbd>), flèches | retirer, déplacer la vue sélectionnée du porte-film (<kbd>Maj</kbd> : 1 mm) |

## Les actions sans touche

Celles-ci n'en ont pas tant que vous ne [leur en donnez pas une](#changer-une-touche) ; la
[liste des actions](#chercher-une-action) les a aussi.

| | Actions |
|---|---|
| Affichage | Montrer toutes les vues ; Montrer les vues gardées ; Montrer les vues écartées |
| Vues | Laisser les vues hors de l'analyse ; Ramener les vues au rouleau, leur aspect gardé ; Ramener les vues au rouleau, leurs réglages gardés |
| Sélection | Inverser la sélection ; Sélectionner les vues réglées à part ; Sélectionner les vues en écart au rouleau ; Sélectionner les vues poussiéreuses ; Sélectionner les vues floues ; Sélectionner les vues écartées |
| Recadrer | Tourner le cadre ; Tracer l'horizon ; Redresser la perspective tout seul ; Redresser les verticales seules ; Réinitialiser le recadrage |
| Masques | Dessiner un cercle ; Dessiner un dégradé ; Peindre un masque |
| Tirage | Bande d'essai de la pose ; Bande d'essai du grade |
| Numériser | Éjecter le porte-film |
| Rouleau | Nouveau rouleau… ; Importer des images… ; Recalculer le rouleau ; Renuméroter les vues… ; Protéger les scans… ; Garder une version… |
| Bibliothèques | Modifier les recettes… ; Modifier les signatures… ; Modifier les bordures… ; Gérer les préréglages… ; Enregistrer ces réglages en préréglage… |
| Application | Montrer les performances ; Montrer le rapport ; Ouvrir le guide d'utilisation |

## La souris

- <kbd>Ctrl</kbd>+**molette sur un réglage** le change d'un pas par cran
  (avec <kbd>Maj</kbd> aussi : un pas fin). Seule, la molette fait défiler le
  panneau, où que soit le pointeur.
- Un **clic sur le nombre d'un réglage** permet de le taper, avec un point ou
  une virgule ; <kbd>Entrée</kbd> termine.
- Un **double-clic sur le nom d'un réglage ou sur son curseur** le remet
  à sa valeur par défaut (celui d'une vue : à celle du rouleau).
- Un **clic droit sur une vue** de la planche ou du bandeau de film
  la tourne, copie ou colle ses réglages, les réinitialise, ou supprime la vue.
- <kbd>Ctrl</kbd>+**molette** sur la planche agrandit ou réduit
  ses vues.
- Dans la vue en grand et sur l'écran Numériser : la molette zoome, un
  glisser (avec <kbd>Espace</kbd> enfoncée, ou le bouton droit ou du milieu
  sur les vues du scan) déplace l'image.

Une courte note sur la vue dit ce qu'une touche a fait.
