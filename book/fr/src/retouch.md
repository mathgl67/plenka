# Retoucher poussières, poils et rayures à la main

Ce que [le nettoyage](dust.md) laisse, un poil sur un visage, une rayure en
travers d'un ciel, des poussières sur un film noir et blanc, se couvre à la
main : un endroit propre voisin est posé sur le défaut.

## Couvrir un défaut

Ouvrez la vue, puis cliquez sur **Retoucher** (<kbd>S</kbd>). Zoomez à 100 %
(<kbd>Z</kbd>) : c'est là que se jugent les défauts.

1. Réglez la largeur, un peu plus que celle du défaut : <kbd>[</kbd>
   <kbd>]</kbd>, <kbd>Maj</kbd>+molette, ou **Largeur mm** dans le panneau.
2. Cliquez sur une poussière. Pour un poil ou une rayure, suivez-le au
   pinceau.
3. Regardez le résultat. Le contour ambre est ce que vous avez couvert, celui
   en tirets l'endroit propre qui l'a couvert.

Si l'endroit propre est mal choisi, faites glisser le contour en tirets vers
un meilleur, ou appuyez sur <kbd>X</kbd> pour en avoir un autre.

> [!TIP]
> Gardez des traits étroits. Un trait large posé en travers d'un contour, une
> branche devant le ciel, l'étale.

## Corriger ou Cloner

| | |
|---|---|
| **Corriger** | le grain de l'endroit propre, avec le ton de ce qui entoure le défaut : pour presque tout |
| **Cloner** | l'endroit propre copié tel quel : le long d'un contour, ou sur un motif, où vous choisissez vous-même la source |

**Douceur** règle la douceur du bord du trait.

## Changer une retouche

Cliquez sur une retouche pour la choisir. Ensuite :

| | |
|---|---|
| la faire glisser | la déplacer, avec son endroit propre |
| faire glisser le contour en tirets | choisir un autre endroit propre |
| le panneau | changer son type, sa largeur, sa douceur |
| <kbd>X</kbd>, **Autre source** | laisser plenka trouver un autre endroit propre |
| <kbd>Suppr</kbd>, **Supprimer** | la retirer |
| <kbd>O</kbd> | masquer ou montrer les contours |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd> | annuler, un geste à la fois |

<kbd>Espace</kbd>+glisser déplace l'image. <kbd>Échap</kbd> lâche la
retouche, puis quitte l'outil. **Tout effacer** retire toutes les retouches de
la vue.

Les retouches appartiennent à une seule vue : elles ne sont pas copiées avec
ses réglages, et **Réinitialiser la vue** les garde. Elles restent sur
leur défaut quand vous recadrez, redressez ou tournez l'image.

## Pas dans le DNG

Les retouches sont dans les positifs TIFF et JPEG. Un
[DNG](output-formats.md#dng) est un raw, fait pour être retouché ensuite : il
ne les a pas, comme il garde les points que `--dust` enlève. Le nettoyage
infrarouge y est.

## Dans plenka.toml et en ligne de commande

Les retouches sont écrites dans [`plenka.toml`](settings-file.md), sous le
numéro de la vue :

```toml
[frames.7]
retouch = [
  "heal:0.3:12.4,8.1",                                 # une poussière
  "heal:0.2:20,5 21.5,6.2 22,8;from=0.8,-0.4",         # un poil
  "clone:0.4:30.2,15;from=0,1.2;feather=0.5",
]
```

Chacune est son type (`heal` corrige, `clone` clone), sa largeur en mm, puis
les endroits où elle passe, en mm depuis le coin en haut à gauche du scan tel
qu'il est dans le fichier, avant d'être redressé, recadré ou tourné.

| Ensuite, avec `;` | |
|---|---|
| `from=<droite>,<bas>` | à quelle distance est l'endroit propre, en mm ; `heal` en trouve un sans cela, `clone` en a besoin |
| `feather=<0 à 1>` | la douceur, 0,3 par défaut (à écrire `0.3`) |

`plenka convert` prend la même chose avec `--retouch`, une fois par
retouche ; c'est fait pour une seule vue :

```sh
plenka convert 2026-014/07.tiff -o 07-positif.tiff --retouch "heal:0.3:12.4,8.1"
```

La largeur va jusqu'à 5 mm, et une vue a 1000 retouches au plus.
