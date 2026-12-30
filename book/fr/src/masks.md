# Éclaircir ou assombrir une partie de l'image

Un ciel trop clair, un visage dans l'ombre : un **masque** change une partie
de l'image et laisse le reste, comme un tireur qui masque et fait venir sous
l'agrandisseur.

## Tracer un masque

Ouvrez la vue, puis cliquez sur **Masques** (<kbd>M</kbd>). Le panneau de droite
montre les masques de la vue à la place de ses réglages.

1. Prenez une forme : **Cercle**, **Dégradé** ou [**Pinceau**](#le-pinceau).
2. Glissez sur l'image. Un cercle part du milieu de ce qu'il faut changer, un
   dégradé de là où l'effet est entier jusqu'à là où il finit. Tenez
   <kbd>Maj</kbd> pour un cercle parfait ou un dégradé droit. Un clic seul en
   pose un de taille courante.
3. Bougez ses curseurs dans le panneau. La zone du masque est montrée en rouge
   tant qu'il ne change rien.

Chaque masque a une épingle : glissez-la pour déplacer le masque, ou cliquez
dessus pour choisir le masque. Celui qui est choisi montre ses poignées : les
rayons d'un cercle et l'anneau qui le tourne, les deux bouts d'un dégradé.
Partout ailleurs, glisser déplace l'image.

| | |
|---|---|
| pointer une épingle, ou un masque de la liste | voir où il agit |
| **Toujours montrer le masque en rouge** (<kbd>O</kbd>) | colorer en rouge la partie de l'image que change le masque choisi, même une fois qu'il change quelque chose ; jamais dans l'export |
| l'œil | voir l'image sans ce masque |
| **Inverser** | agir partout sauf sur la forme |
| **Suivre les contours** | s'arrêter aux contours de l'image, [voir plus bas](#suivre-les-contours) |
| **Tons** | n'agir que sur les tons clairs ou sombres, [voir plus bas](#certains-tons-seulement) |
| **Grain et netteté** | adoucir le grain ou accentuer la netteté ici plus qu'ailleurs (sous 0, moins) ; à juger à 100 % (<kbd>Z</kbd>) |
| **EV**, **Stops** | comment l'exposition est comptée : en EV, ou [comme sous l'agrandisseur](darkroom.md#les-variantes-et-les-masques-en-stops), où plus assombrit (pas sur les diapositives) |
| double-clic sur un curseur | retour à sa valeur par défaut |
| <kbd>Suppr</kbd> | supprimer le masque choisi |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd> | annuler le dernier geste |
| <kbd>Échap</kbd> | reposer la forme, puis quitter l'outil (comme **Terminé**) |

Un masque est toujours propre à la vue, même quand plusieurs vues sont
sélectionnées. Il reste quand la vue revient aux réglages du rouleau ;
**Tout effacer** les retire.

## Le pinceau

**Pinceau** peint un masque à la main : chaque trait va sur le même masque,
jusqu'à ce que <kbd>Échap</kbd> repose le pinceau. Il corrige aussi les autres
formes : choisissez un masque, puis, sous **Affiner au pinceau**, **Peindre** le complète et **Gommer** en
retire, un arbre d'un ciel assombri par exemple.

| | |
|---|---|
| glisser, ou cliquer | peindre un trait, ou un point |
| <kbd>Ctrl</kbd> tenu en commençant | gommer à la place (ou peindre, quand on gomme) |
| <kbd>[</kbd> <kbd>]</kbd>, <kbd>Maj</kbd>+molette | un pinceau plus petit, plus grand |
| <kbd>Espace</kbd>+glisser, molette | déplacer l'image, zoomer |

Tant que le pinceau est en main, le masque est en rouge sur l'image, même quand
il change déjà quelque chose : <kbd>O</kbd> retire le rouge pour juger l'effet,
et il se cache pendant qu'un curseur bouge.

**Pinceau mm**, **Bord doux** et **Opacité** valent pour les traits suivants ;
ceux déjà peints restent comme ils sont. Repasser sur un trait, pour
peindre ou pour gommer, ne le renforce pas : gommer à 0,5 laisse au plus la
moitié de l'effet, une fois ou dix.

## Suivre les contours

Cochez **Suivre les contours** et le masque s'arrête aux limites qu'il
rencontre dans l'image : peignez un ciel grossièrement, en débordant un peu sur
les toits et les arbres, et ceux-ci restent comme ils étaient. Le rouge montre
le résultat.

Il faut une nette différence de luminosité entre les deux côtés, et la
recherche ne se fait que près du bord du masque : ce qui est bien à l'intérieur
y reste. Là où il n'y a pas de limite, au milieu d'un ciel uni, le bord du
masque devient plus doux. L'exposition et les autres réglages ne déplacent pas
le masque.

## Certains tons seulement

Un dégradé sur un ciel assombrit aussi l'arbre qui est devant. Ouvrez **Tons**
et montez **Plus sombre** : le masque épargne alors ce qui est plus sombre, et
l'arbre garde sa lumière. Baissez au contraire **Plus clair** pour n'agir que sur
les ombres. Le rouge montre ce qui reste du masque pendant que vous les
déplacez.

**Douceur** règle à quel point le masque s'estompe progressivement au-delà de
ces tons. Avec une forte exposition, gardez-la large : trop étroite, elle laisse
des contours visibles, ou rend ce qui était plus clair plus sombre que son
entourage.

Ces tons sont ceux du film, de 0 (son point noir) à 1 (son point blanc) :
l'exposition et la balance ne déplacent pas le masque. Le réglage se combine avec
**Suivre les contours**.

## Le même masque sur d'autres vues

Pour une série sous le même ciel : dans l'outil, <kbd>Ctrl</kbd>+<kbd>C</kbd> copie le
masque choisi (tous si aucun ne l'est). Sélectionnez les autres vues, puis
<kbd>Ctrl</kbd>+<kbd>V</kbd> l'ajoute à chacune, au même endroit de son image. Ajustez-le
vue par vue s'il le faut.

Hors de l'outil, <kbd>Ctrl</kbd>+<kbd>C</kbd> copie les réglages de la vue sans ses
masques.

## Dans plenka.toml

Les masques sont écrits dans [`plenka.toml`](settings-file.md), sous le numéro
de la vue, où ils peuvent aussi être modifiés :

```toml
[frames.7]
zone = [
  "gradient:30,4,30,20;exposure=-0.8;clarity=0.3",  # le ciel
  "circle:22,31,6,8;feather=0.7;exposure=0.6",      # un visage
]
```

Un masque est une forme, puis ce qu'il change, séparés par des `;`. Plusieurs
masques s'ajoutent. La liste d'une vue remplace celle du rouleau ;
`zone = []` n'en laisse aucun.

## La forme

Les places sont en millimètres du film, depuis le coin en haut à gauche du
**scan tel qu'il a été fait** : avant d'être recadré, tourné ou retourné en
miroir. Le masque reste ainsi sur son sujet quel que soit le recadrage, et à
toute taille d'export. La vue Négatif (<kbd>N</kbd>) montre le scan ainsi.

| Forme | |
|---|---|
| `gradient:x0,y0,x1,y1` | un dégradé : entier à la première place et avant elle, il s'efface jusqu'à la seconde ; deux places proches donnent une limite presque nette |
| `circle:x,y,rx,ry` | une ellipse : son centre, ses deux rayons ; un cinquième nombre la tourne, en degrés |
| `brush` | rien que ses traits de pinceau |

`feather=0..1` règle la douceur du bord d'un cercle (0.5), et `invert`
retourne la forme : dehors au lieu de dedans. `follow` ajuste le masque
aux contours de l'image. `tones=0.6,1` le limite aux tons de 0.6 à 1 ; un
troisième nombre est la douceur (0.3).

Des **traits de pinceau** complètent n'importe quelle forme, ou la gomment :
`paint=` ou `erase=`, puis le diamètre du pinceau en mm, sa douceur et son
opacité (0 à 1), puis les places où il passe. Un arbre retiré d'un ciel
assombri :

```toml
zone = ["gradient:30,4,30,20;exposure=-0.8;erase=3,0.5,1:41,18 41.5,12 40,7"]
```

Repasser sur un trait ne le renforce pas.

## Ce qu'il change

| Réglage | |
|---|---|
| `exposure=-3..3` | en diaphs |
| `contrast=-1..1` | comme [`--contrast`](converting.md#ton) |
| `clarity=-1..1` | la matière ressort (nuages, écorce), ou s'adoucit sous 0 |
| `saturation=-1..1` | en couleur seulement |
| `balance=r,g,b` | en couleur seulement, en diaphs : `0.1,0,-0.1` réchauffe |
| `grain=-1..1`, `sharpen=-1..1` | ajoutés au [`--grain` et au `--sharpen`](converting.md) de la vue : grain plus doux, plus de netteté, ou moins |
| `amount=0..1` | la part de tout cela qui est appliquée (1) |
| `off` | le masque est gardé, mais pas appliqué |

Les masques passent avant l'épaule des hautes lumières : un ciel assombri
retrouve ses nuages au lieu de devenir gris. Un DNG linéaire n'en a pas : il
est fait pour être retouché ailleurs.

## En ligne de commande

```sh
plenka convert 2026-014/07.tiff -o ciel.tiff --zone "gradient:30,4,30,20;exposure=-0.8"
```

`--zone` se donne une fois par masque, et vaut pour chaque vue convertie qui
n'a pas ses propres masques.
