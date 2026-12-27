# Numériser un rouleau entier, à tout format

## Un rouleau plus long que le porte-film

**Dans l'interface**, chargez les bandes suivantes et refaites l'aperçu : le
lot suivant rejoint le rouleau, numéroté à la suite des vues déjà là. Le
clavier le fait : <kbd>Ctrl</kbd>+<kbd>P</kbd> montre l'écran Numériser,
pressé à nouveau il fait l'aperçu du porte-film,
<kbd>Ctrl</kbd>+<kbd>Entrée</kbd> numérise les vues trouvées.

**En ligne de commande**, chargez les bandes suivantes et relancez la même
commande. Les vues sont
numérotées à la suite de celles déjà numérisées (`--first N` fixe le
numéro, rarement utile), et un scan n'est jamais écrasé. `--convert` sur
le dernier lot convertit tout le rouleau d'un coup. Ne convertissez qu'à la
fin, pour que le rouleau soit analysé ensemble et que sa planche contact
porte toutes les bandes :

```sh
plenka scan-frames --film color --ice -o 2026-014/     # bandes 1-3 : vues 1-18
plenka scan-frames --film color --ice -o 2026-014/     # bandes 4-6 : vues 19-36
plenka scan-frames --film color --ice -o 2026-014/ --convert --contact-sheet
```

## Vues qui se touchent, vues vides

Donnez le format du film, avec **Format** dans l'interface ou `--frame-size`
en ligne de commande, et plenka sait à quoi s'attendre. C'est `135`, `half` (demi-format),
`xpan`, `645`, `6x6`, `6x7`, `6x8`, `6x9`, `6x12`, `6x17`, plan-films
`4x5`, `5x7`, `8x10`, ou `LxW` en mm (le long du film x en travers). La
détection alors :

- sépare les vues qui se touchent (une nuit sombre qui déborde sur sa
  voisine) ;
- garde les vues vides entre deux images, pour que la numérotation suive
  le film ;
- fixe la largeur en travers du film à celle du format (1 mm de plus, les
  appareils diffèrent) là où le bord du film ne se voyait pas ;
- prend un plan-film comme une seule vue.

Sans lui, une bande d'au moins trois images de même longueur (à 5 % près)
donne son propre pas, et les deux premiers points se font avec : vues
collées séparées, vues vides gardées. La liste des vues dit lesquelles ont
été séparées ou sont vides ; une vue vide est numérisée aussi, pour que
les numéros suivent le film.

Avec `--convert`, le format donne aussi au recadrage la taille de l'image
quand le rouleau a trop peu de vues pour la mesurer.

Les bandes peuvent être dans la longueur du porte-film (V600 à V850) ou en
travers (Expression 1680) : plenka le voit. En travers, les vues sont
numérotées de gauche à droite, rangée par rangée.

## Corriger les vues à la main

Dans l'interface, sur l'aperçu, avant de numériser :

- Faites glisser une vue pour la déplacer, ses bords pour la
  redimensionner.
- Glissez sur le porte-film pour dessiner une vue que la détection a
  manquée.
- <kbd>Suppr</kbd> retire la vue sélectionnée ; les flèches la déplacent de
  0,1 mm (1 mm avec <kbd>Maj</kbd>).
- Molette (ou <kbd>+</kbd> <kbd>-</kbd>) pour zoomer ; glissez avec
  <kbd>Espace</kbd> enfoncée, ou avec le bouton droit ou du milieu, pour
  déplacer la vue.

Pour placer les vues plus précisément, choisissez une résolution plus fine
dans **Aperçu à**.

## Quelle résolution

2400 dpi est la valeur par défaut, et une bonne valeur : le V850 distingue
des détails d'environ 10 µm sur le film. Une résolution plus haute donne des
fichiers plus gros, remplis surtout de grain. **Échantillons** (`--samples`)
réduit le bruit propre du scanner, qui ne se voit que dans les zones très
denses.

## Film sur la vitre

Pour les 8x10 et autres plan-films, ou un film qu'aucun porte-film ne
prend : **Film sur** > **Vitre** dans l'interface, `--source glass` en ligne
de commande. Le scanner utilise alors la zone de la vitre et fait la mise au
point sur la vitre. Il n'y a pas de passe infrarouge là (le Digital ICE du
scanner ne fonctionne que dans la zone des porte-films), et aucun niveau
du noir de porte-film n'est mesuré (donnez `--black` si besoin). La
détection cherche le film comme dans un porte-film ; si elle le manque,
dessinez la vue à la main dans l'interface.

## Mise au point

Le V850 fait la mise au point pour les porte-films avec `--source holder`
(le défaut de `scan-frames`) et sur la vitre avec `--source glass`. Il n'y
a pas de mise au point manuelle : le scanner l'ignore.
