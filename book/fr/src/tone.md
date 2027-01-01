# Régler l'exposition et le contraste

Travaillez d'abord sur le **rouleau entier** : les vues ont été analysées
ensemble, et un même réglage leur convient le plus souvent. Donnez ensuite
ses propres réglages à une vue qui en a besoin : double-cliquez dessus.

## Avec les curseurs

1. **Exposition** : automatique par défaut. Bouger le curseur la règle à la
   main, en diaphs ; le point devant son nom revient à l'automatique.
2. **Contraste** : plus ou moins, autour du gris moyen.
3. **Ton local** : ouvre les ombres et retient les ciels, comme un tireur
   qui masque et fait venir.
4. **Hautes lumières** et **Ombres** : les zones claires seules, ou les sombres.
   Voir [plus bas](#un-ciel-pâle-un-coin-sombre--hautes-lumières-et-ombres).
5. **Clarté** : fait ressortir la matière, l'écorce ou les nuages, sans
   halo.

![Le ton local à 0, 0,5 et 1](images/local-tone.webp)
*Le ton local à 0, à 0,5 (par défaut) et à 1 : le ciel et le dôme reviennent.*

L'histogramme en haut du panneau montre ce qui est écrêté. Pour voir l'effet
d'un changement, **Avant/après** (<kbd>A</kbd>) :

![Avant et après](images/compare.webp)
*Plus de contraste. Avant à gauche, après à droite.*

## À l'œil : les variantes {#à-lœil--lanneau}

Vous savez ce que vous voulez en le voyant ? **Variantes** (<kbd>G</kbd>), puis
**Ton**, montre la vue parmi huit variantes : plus claire en haut, plus
sombre en bas, moins contrastée à gauche, plus à droite. Cliquez sur
la meilleure, et les variantes recommencent autour d'elle. En noir et blanc, elles
sont toujours en ton.

![Les variantes en ton](images/ring-tone.webp)
*Les variantes en ton : l'exposition en haut et en bas, le contraste à gauche et à droite.*

Son **pas** (0,1, 0,2 ou 0,4) déplace l'exposition d'autant de diaphs et le
contraste d'autant. Un clic règle l'**Exposition** et le
**Contraste** de cette vue seule. Ceux de tout le rouleau se règlent sur la
[planche](light-table.md).

En noir et blanc, **Stops** au lieu de **EV** va par stops sous l'agrandisseur et par
demi-grades : voir [Tirer comme sous l'agrandisseur](darkroom.md).

## Une partie de l'image

Un ciel trop clair, un visage dans l'ombre : **Masques** (<kbd>M</kbd>), voir
[Éclaircir ou assombrir une partie de l'image](masks.md).

## Un ciel pâle, un coin sombre : hautes lumières et ombres

**Hautes lumières** et **Ombres** (dans **Ton**) ne déplacent que les zones
claires, ou que les sombres, comme un tireur qui fait venir un ciel et retient un
coin sombre :

- **Hautes lumières** au-dessous de 0 ramène un ciel presque blanc ; au-dessus,
  éclaircit les zones claires.
- **Ombres** au-dessus de 0 ouvre ce qui est dans le noir ; au-dessous, l'assombrit.

Le gris moyen, la matière de chaque zone et les couleurs ne bougent pas. **Ton
local** fait les deux à la fois, et agit par défaut : prenez ces deux curseurs
quand une seule extrémité doit bouger. Pour un ciel parmi d'autres, un
[masque](masks.md).

## Points noir et blanc : la pipette

Les points noir et blanc d'un négatif (dans l'**Essentiel** des réglages)
sont automatiques par défaut, un **A** devant leur nom : mesurés sur le
rouleau, une petite part de ses pixels écrêtée (**Écrêtage noir %**,
**Écrêtage blanc %**, sous **Ton**, **Plus…**).

**À la pipette**, sur ce qui doit être noir ou blanc :

1. Cliquez sur la pipette près du nom du point, ou appuyez sur <kbd>I</kbd> (deux
   fois pour le point blanc). La vue s'ouvre sur le positif : la vue choisie,
   sinon la première.
2. Cliquez sur ce qui doit être noir (une ombre profonde), ou blanc (une lumière
   sans détail, un mur blanc). Les densités du film à cet endroit, sur 0,3 mm,
   deviennent le point. <kbd>Échap</kbd> repose la pipette sans rien changer.

Prise sur la planche sans vue sélectionnée, la pipette règle tout le rouleau, et la planche revient ensuite ;
prise dans les réglages d'une vue, cette vue. Sur un film couleur, le point est
aussi rendu neutre : un mur gris pris comme blanc sort sans dominante.

**Aux curseurs** : cliquez sur le **A**. Les valeurs mesurées restent, en densités
du film au-dessus de sa base (R, G, B en couleur), et peuvent être
glissées. Le curseur au-dessus d'elles déplace tous les canaux d'autant : leur
équilibre, la couleur qu'une pipette a rendue neutre, reste. <kbd>Ctrl</kbd>+molette
au-dessus de lui fait de même, comme <kbd>Haut</kbd> et <kbd>Bas</kbd> une fois
un clic fait sur son nom, ou <kbd>3</kbd>, <kbd>4</kbd>. Déplacé quand il est
automatique, il règle le point.

Un point blanc réglé est blanc : l'exposition automatique vaut alors 0 (le
point pris juste sous le blanc, l'épaule au-dessus). **Exposition** le
déplace encore.

![La courbe et la pipette](images/curve-pick.webp)
*Une courbe sur le rouleau, son histogramme derrière ; la pipette attend un clic sur ce qui doit être noir.*

## La courbe

**Courbe** (dans **Ton**) change les niveaux de gris du positif. **Graphe**
affiche ou replie son graphe, aussi large que le panneau : en travers, le
niveau tel qu'il était ; en hauteur, tel qu'il devient ; l'histogramme du
rouleau (ou de la vue) derrière.

- **Un point** : cliquez pour l'ajouter, faites-le glisser ; un double-clic
  ou un clic droit dessus l'enlève.
- **Plus de contraste** : un S, un point baissé dans les ombres, un relevé dans
  les hautes lumières.
- **Des noirs gris, des blancs plus ternes** : relevez l'extrémité de gauche,
  baissez celle de droite.
- **Tout enlever** : la flèche ronde au bout de sa ligne.

Elle agit sur la luminance : les couleurs gardent leur teinte, et une couleur
vive est retenue plutôt qu'écrêtée.

### Les courbes classiques, et les vôtres

La liste sur la ligne de la courbe part d'une courbe classique : Linéaire,
Contraste faible, Contraste moyen, Contraste fort, Mat (noirs gris, blancs plus
ternes), Plus clair, Plus sombre, Ombres ouvertes ; puis les vôtres. Elle montre
laquelle est la courbe, ou « personnalisée » une fois déplacée.

**Enregistrer…**, sous le graphe, garde la courbe sous un nom à vous, pour tous
les rouleaux ; **Retirer** oublie celle affichée. Vos courbes sont dans
[`curves.toml`](files.md#curvestoml--vos-courbes). Un rouleau garde les points de celle
choisie, pas son nom : il se rend de même sur un autre ordinateur.

![Les courbes au choix](images/curve-presets.webp)
*Les courbes classiques, puis celles de l'utilisateur.*

## Des coins plus sombres : le vignetage

**Vignetage** (dans **Ton**) assombrit les coins, comme un tireur qui fait
venir les bords pour retenir le regard dans l'image : à -1, ils reçoivent
un diaph de moins. Vers la droite, il les éclaircit, contre un objectif qui
les a assombris. Il suit le recadrage, et 0 l'enlève. **Taille du
vignetage** est la part de l'image qu'il laisse intacte : augmentez-la pour
garder l'effet dans les coins, baissez-la pour un dégradé plus doux. Pendant
le recadrage, le scan est montré sans lui.

## En ligne de commande

```sh
plenka convert 2026-014/ --exposure 0.5 --contrast 0.2 --local 0.7
plenka convert 2026-014/ --curve medium-contrast
plenka convert 2026-014/ --highlights -0.5 --shadows 0.3
plenka convert 2026-014/ --vignette -0.7
```

Les valeurs et leurs défauts sont dans [Ton](converting.md#ton).
