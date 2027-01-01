# Numériser un rouleau entier, quel que soit le format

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

## Une vue réglée pendant que le rouleau grandit

Le rouleau est analysé à nouveau à chaque vue numérisée : son exposition et son
contraste bougent donc jusqu'à la dernière bande. Une vue que vous avez réglée ne bouge
pas avec eux : dès son premier réglage de ton ou de couleur (exposition,
contraste, balance, courbe, masque…), elle garde l'analyse sur laquelle vous la
voyez, et l'export écrit ce que vous avez vu. Les vues non réglées suivent le
rouleau. Un changement des réglages de film du rouleau (gamma du film, base du
film, écrêtage…) atteint toujours toutes les vues.

Quand le rouleau s'est éloigné d'elle de plus de 0,05 diaph, la vue est marquée
**écart au rouleau**, et la ligne sous l'histogramme dit de combien (*+0.40 diaph
d'écart au rouleau*). Il n'y a rien à faire : la vue est telle que vous l'avez
réglée. Pour l'accorder de nouveau à ses voisines, cliquez sur ce texte, ou faites
un clic droit sur la vue, **Ramener au rouleau actuel** :

- **Garder son aspect** : ses réglages sont convertis pour que l'image reste la
  même. Exact en noir et blanc ; très proche en couleur, et l'écart est dit ;
- **Garder ses réglages** : les valeurs restent, et l'image change comme le
  rouleau a changé.

Pour toutes à la fois, une fois le rouleau numérisé : **Sélectionner** > **Vues en
écart au rouleau**, puis le clic droit.

Revenue aux réglages du rouleau (**Réinitialiser la vue**), une vue suit à nouveau
le rouleau. Des réglages copiés sur une autre vue du rouleau emportent leur analyse,
pour que les deux s'accordent ; sur un autre rouleau, ils prennent la sienne.

## Une vue qui ne devrait pas compter

Une amorce, une mire ou une vue d'un autre film peut tirer tout le rouleau :
clic droit, **Ne pas compter dans le rouleau**. Elle reste rendue et exportée. Une
seule image inhabituelle en a rarement besoin : sur douze vues, une seule déplace
les autres de moins d'un dixième de diaph.

## Vues qui se touchent, vues vides

Donnez le format du film, avec **Format** dans l'interface ou `--frame-size`
en ligne de commande, et plenka sait à quoi s'attendre. C'est `135`, `half` (demi-format),
`xpan`, `645`, `6x6`, `6x7`, `6x8`, `6x9`, `6x12`, `6x17`, plan-films
`4x5`, `5x7`, `8x10`, ou `LxW` en mm (le long du film x en travers). La
détection alors :

- sépare les vues qui se touchent (une photo de nuit qui se confond avec
  sa voisine) ;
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

Dans l'interface, sur l'aperçu, avant de numériser : déplacez les vues,
redimensionnez-les, dessinez celles qui manquent. Les gestes et les touches
sont dans [L'écran Numériser](scan-screen.md#4-vues). Pour les placer plus
précisément, choisissez une résolution plus fine dans **Aperçu à**.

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
