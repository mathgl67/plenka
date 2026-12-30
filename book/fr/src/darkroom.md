# Tirer comme sous l'agrandisseur

Vous connaissez mieux le labo que les curseurs ? **Tirage** (<kbd>T</kbd>), dans la
vue en grand, règle un négatif avec les deux commandes d'un agrandisseur : la
**pose**, en stops, et le **grade** du papier. Il écrit l'**Exposition** et le
**Contraste** propres à la vue, et rien d'autre : les réglages les montrent, et
vous passez de l'un à l'autre comme vous voulez.

Comme sur le papier, **plus de pose assombrit**.

## Trouver les hautes lumières, puis les ombres

1. Ouvrez la vue et appuyez sur <kbd>T</kbd>.
2. Sous **Bande d'essai**, choisissez **Pose** : sept essais côte à côte, du plus
   clair au plus sombre. Cliquez sur celui dont les hautes lumières sont justes.
3. Choisissez **Grade** : sept grades, du plus doux au plus dur. Cliquez sur celui
   dont les ombres sont justes.
4. Affinez : un **pas** plus fin (1/6, 1/12), **Plus clair** et **Plus sombre**,
   **Plus doux** et **Plus dur**.

Les hautes lumières restent où la pose les a mises quand le grade change : plenka
corrige l'exposition, comme un jeu de filtres calibrés. Ce qu'il tient est un
blanc qui commence à contenir de la texture (une densité de 0,10 sur le papier).
La correction est écrite sous le grade.

| | |
|---|---|
| <kbd>Haut</kbd>, <kbd>Bas</kbd> | un pas plus sombre, un pas plus clair |
| <kbd>Page préc.</kbd>, <kbd>Page suiv.</kbd> | un demi-grade plus dur, plus doux |
| **Comme le rouleau** | revenir à l'exposition et au contraste du rouleau : 0 stop |
| <kbd>Échap</kbd> | ranger la bande, puis l'outil |

Les stops se comptent à partir de l'exposition du rouleau. Un **≈** dit que la
valeur est entre deux pas : réglée par un curseur, par exemple.

## Les bandes d'essai

**Toute l'image** donne à chaque essai une bande de l'image, comme une bande posée
en déplaçant un carton. **Un seul endroit** montre sept fois le même endroit :
cliquez ou glissez sur la petite image pour le choisir, sur la haute lumière qui
compte pour la pose, sur une ombre pour le grade. Chacune des deux bandes garde
son endroit tant que vous restez sur la vue.

Les grades vont par demis autour de celui de la vue. **Grades entiers** les montre de
00 à 5, pour un premier essai.

Une bande reste comme elle est une fois un essai cliqué : cliquez sur un autre pour
comparer. Un essai gris et vide est au-delà de ce que peut l'**Exposition**.

## Les variantes et les masques en stops

- [**Variantes**](tone.md#à-lœil--lanneau) (<kbd>G</kbd>), en noir et blanc : **Stops** au
  lieu de **EV** met un pas de pose en haut et en bas, un demi-grade à gauche et à
  droite, les hautes lumières tenues.
- [**Masques**](masks.md) (<kbd>M</kbd>) : avec **Stops**, la **Pose locale** se compte comme
  sous l'agrandisseur. Faire venir, +1/3, assombrit ; masquer, -1/3, éclaircit.

Le choix est le même pour les deux, et il est retenu.

## Ce qu'est un grade ici

Les grades sont ceux d'un papier en général, par leur étendue ISO R : 180 pour le
grade 00, 110 pour le 2, 40 pour le 5. plenka calcule le contraste qui donne cette
étendue sur votre film. Un même **Contraste** n'est donc pas le même grade sur deux
rouleaux, et un négatif doux par lui-même demande un grade plus dur, comme au
labo. La courbe propre d'un papier n'est pas imitée.

- Les **négatifs couleur** ont la pose et ses bandes, pas les grades. Les
  **diapositives** n'ont rien de tout cela : elles ne se tirent pas d'un négatif.
- Le [**Ton local**](tone.md) adoucit les grandes plages, un ciel surtout, et fait
  donc paraître les grades durs moins durs. Mettez-le à 0 pour un tirage droit.
- Un **DNG** prend l'exposition mais pas le contraste, donc sans le grade qui va
  avec. Exportez un TIFF ou un JPEG pour garder le tirage.
