# Éclaircir ou assombrir une partie de l'image

Un ciel trop clair, un visage dans l'ombre : un **masque** change une partie
de l'image et laisse le reste, comme un tireur qui masque et fait venir sous
l'agrandisseur.

> [!NOTE]
> L'interface montre et exporte les masques, mais ne les dessine pas
> encore : pour l'instant, ils s'écrivent dans le `plenka.toml` du rouleau,
> ou se donnent à `plenka convert`.

## Un masque pour une vue

Dans [`plenka.toml`](settings-file.md), sous le numéro de la vue :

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
retourne la forme : dehors au lieu de dedans.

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
| `amount=0..1` | la part de tout cela qui est appliquée (1) |
| `off` | le masque est gardé, mais pas appliqué |

Les masques passent avant l'épaule des hautes lumières : un ciel assombri
retrouve ses nuages au lieu de devenir gris. Un DNG linéaire n'en a pas : il
est fait pour être retouché ailleurs.

## En ligne de commande

```sh
plenka convert 2026-014/2026-014-07.tiff -o ciel.tiff --zone "gradient:30,4,30,20;exposure=-0.8"
```

`--zone` se donne une fois par masque, et vaut pour chaque vue convertie qui
n'a pas ses propres masques.
