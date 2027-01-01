# La planche

Un rouleau s'ouvre sur la planche : toutes les vues du rouleau,
rendues comme l'export les écrira.

![La planche](images/light-table.webp)
*Chaque vue sur son passe-partout gris moyen, son numéro et ses marques au-dessus.*

Chaque vue apparaît une fois mesurée, d'abord sur sa propre analyse
(atténuée), puis sur celle du rouleau une fois toutes mesurées. Les vues
visibles sont rendues en premier.

- Cliquez sur une vue pour la sélectionner ; double-cliquez (ou
  <kbd>Entrée</kbd>) pour la [vue en grand](frame-view.md).
- [Sélectionnez-en plusieurs](#plusieurs-vues-à-la-fois) pour les tourner,
  les réinitialiser, les régler, les exporter ou les supprimer d'un coup.
- Un clic droit sur une vue l'ouvre en grand, la tourne, la met en miroir, copie ou colle ses réglages, les
  réinitialise, l'exporte ou la supprime.
- **Supprimer la vue…** (clic droit, ou <kbd>Suppr</kbd> sur les vues
  sélectionnées) retire des vues du rouleau, après confirmation : leurs
  scans et leurs passes infrarouges vont à la corbeille du système, leurs
  réglages propres et leurs informations sont retirés (l'[historique](history.md#les-versions-précédentes)
  du rouleau les garde). Les positifs déjà exportés restent. C'est impossible
  pendant une mesure, un export ou un scan.
- <kbd>X</kbd> (ou **Écarter**, dans la barre et au clic droit) **écarte** les vues sélectionnées :
  une vide, une ratée, la moins bonne de deux. Elles restent dans le rouleau,
  assombries, mais aucun export ne les écrit et la planche contact ne les
  montre pas ; <kbd>X</kbd> à nouveau les reprend. Elles comptent toujours dans
  l'analyse du rouleau : écarter une vue ne change pas les autres. Dès
  qu'une vue est écartée, le menu **Afficher** choisit les vues montrées : toutes,
  **Les gardées**, **Les écartées**. Avec **Les gardées**, une vue écartée laisse la place à la
  suivante : <kbd>X</kbd> ou <kbd>Droite</kbd> sur chacune trie un rouleau en
  une passe.
- <kbd>+</kbd> <kbd>-</kbd>, <kbd>Ctrl</kbd>+molette, ou **Taille** dans
  le menu **Afficher**, agrandit ou réduit les vues ; les rangées
  remplissent toujours la largeur.
- Chaque vue est posée sur un passe-partout gris moyen ; les trois carrés du
  menu **Afficher**, ou <kbd>F9</kbd>, les mettent sur du noir ou du blanc
  ([le fond](frame-view.md#le-fond)).

## Les marques d'une vue

| Marque | Ce qu'elle dit |
|---|---|
| de petits curseurs, près du numéro | la vue a des **réglages propres** : un réglage, un recadrage à la main, des masques ou une retouche à elle. Sa bulle d'aide dit lesquels (*Réglages propres : exposition +0.3*). Une vue seulement tournée n'a pas de marque : l'image le montre |
| **poussiéreuse** | plus de défauts que les seuils : dans sa passe infrarouge, ou (N&B) en poussières retirées par le dernier export. Nettoyez la bande et numérisez cette vue à nouveau |
| **floue ?** | moins de détails fins que 70 % de la médiane du rouleau : mise au point, bougé, ou image avec peu de détails (ciel, mur uni). Regardez-la à 100 %. Sa note est dans sa bulle d'aide et ses réglages ; elle ne compare que les vues d'un même rouleau |
| **écart au rouleau** | réglée à l'œil, et le rouleau a changé depuis : voir [Une vue réglée pendant que le rouleau grandit](scan-rolls.md#une-vue-réglée-pendant-que-le-rouleau-grandit) |

## Plusieurs vues à la fois

| Pour sélectionner | |
|---|---|
| une vue de plus, ou de moins | <kbd>Ctrl</kbd>+clic |
| toutes celles jusqu'à une vue | <kbd>Maj</kbd>+clic, ou <kbd>Maj</kbd> avec les flèches, <kbd>Début</kbd> ou <kbd>Fin</kbd> |
| toutes les vues | **Sélectionner** > **Tout sélectionner**, ou <kbd>Ctrl</kbd>+<kbd>A</kbd> |
| les autres, ou celles avec leurs réglages propres, en écart au rouleau, poussiéreuses, floues, écartées | le menu **Sélectionner** |
| de nouveau une seule | cliquez dessus, ou <kbd>Échap</kbd> |
| aucune | cliquez à côté des vues, <kbd>Échap</kbd> à nouveau, ou **Tout le rouleau** dans le panneau |

Le bandeau de film sous la [vue en grand](frame-view.md) sélectionne de la
même façon. La vue au bord plus épais est la vue active : l'histogramme,
les valeurs du panneau et la vue en grand sont les siens.

Les icônes de la barre (grisées tant qu'aucune vue
n'est sélectionnée), un clic droit sur une vue
sélectionnée et les touches agissent alors sur toutes :

- **Tourner à gauche**, **Tourner à droite** (les icônes disent leur
  nom sous le pointeur) : chacune depuis sa propre
  rotation ; **Miroir** : toutes pareil ;
- **Réinitialiser** : retour aux réglages du rouleau, les images tracées à
  la main gardées ;
- **Signature** et **Bordure**, à l'étape **Exporter** ou dans le menu :
  [les leurs](signatures.md#bordures), à la place de celles du rouleau ;
- **Supprimer…** : une seule confirmation pour toutes.

Le panneau règle ce qui est sélectionné, une vue ou plusieurs, et passe en ambre :
leurs numéros prennent la place de **Tout le rouleau**, et un réglage que vous changez
prend la même valeur sur chacune. Sans vue sélectionnée, il règle à nouveau le rouleau
entier. Le recadrage, son angle et
sa perspective restent ceux de la vue active. <kbd>Ctrl</kbd>+<kbd>Z</kbd> annule le
changement sur toutes.

## Renuméroter les vues

Un film chargé dans l'autre sens, ou émulsion vers le haut, arrive avec sa
dernière vue en premier. **Renuméroter…** (dans le menu du rouleau, à son nom en haut à gauche, ou au clic droit)
donne aux vues les numéros qu'elles ont sur le négatif. La fenêtre montre le
rouleau dans son nouvel ordre, le numéro de chaque vue dessous, avant de rien
faire :

- **La dernière d'abord** : tout l'ordre à l'envers ;
- **Bande par bande** : de même dans chaque bande de film, les bandes dans leur
  ordre. Pour les scans qui disent où ils étaient dans le porte-film (ceux de
  `scan-frames` et de l'écran Numériser) ;
- **À partir d'un numéro** : le même ordre, à partir du numéro de la première
  vue (la seconde moitié d'un rouleau, à partir de 19) ;
- **À la main** : tapez le numéro sous chaque vue. En taper un y mène aussi
  depuis les autres façons.

Si plusieurs vues sont sélectionnées, elles seules sont renumérotées, sauf si
**Tout le rouleau** est choisi. Deux vues ne peuvent pas avoir le même numéro :
elles sont encadrées en rouge.

Les scans et leurs passes infrarouges sont renommés ; chaque vue garde ses
réglages, ses informations, sa rotation, ses masques.
<kbd>Ctrl</kbd>+<kbd>Z</kbd> l'annule, et les
[versions précédentes](history.md#les-versions-précédentes) sont restaurées
sous les nouveaux numéros. Les positifs déjà exportés gardent leurs anciens
noms : exportez à nouveau le rouleau. C'est impossible pendant une mesure,
un export ou un scan.

Seul l'ordre des vues change : des images vues du mauvais côté se corrigent par
[**Miroir**](crop.md). En ligne de commande :
[`plenka renumber`](other-commands.md#renumber--les-numéros-des-vues).

## Régler, et copier des réglages

Le panneau de droite règle ce que font toutes les vues, ou celles
sélectionnées : voir [Le panneau des réglages](settings-panel.md).
<kbd>Ctrl</kbd>+<kbd>C</kbd> et <kbd>Ctrl</kbd>+<kbd>V</kbd> y
[copient les réglages](settings-panel.md#copier-des-réglages) d'une vue à
d'autres.
