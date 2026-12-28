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
- Un clic droit sur une vue l'ouvre en grand, la tourne, la retourne, copie ou colle ses réglages, les
  réinitialise, l'exporte ou la supprime.
- **Supprimer la vue…** (clic droit, ou <kbd>Suppr</kbd> sur les vues
  sélectionnées) retire des vues du rouleau, après confirmation : leurs
  scans et leurs passes infrarouges vont à la corbeille du système, leurs
  réglages propres et leurs informations sont retirés (l'[historique](history.md#les-versions-précédentes)
  du rouleau les garde). Les positifs déjà exportés restent. Pas pendant
  une mesure, un export ou un scan.
- <kbd>X</kbd> (ou **Écarter**, dans la barre et au clic droit) **écarte** les vues sélectionnées :
  une vide, une ratée, la moins bonne de deux. Elles restent dans le rouleau,
  assombries, mais aucun export ne les écrit et la planche contact ne les
  montre pas ; <kbd>X</kbd> à nouveau les reprend. Elles comptent toujours dans
  l'analyse du rouleau : écarter une vue ne change pas les autres. Dès
  qu'une l'est, le menu **Afficher** choisit les vues montrées : toutes,
  **Les gardées**, **Les écartées**. Avec **Les gardées**, une vue écartée laisse la place à la
  suivante : <kbd>X</kbd> ou <kbd>Droite</kbd> sur chacune trie un rouleau en
  une passe.
- <kbd>+</kbd> <kbd>-</kbd>, <kbd>Ctrl</kbd>+molette, ou **Taille** dans
  le menu **Afficher**, agrandit ou réduit les vues ; les rangées
  remplissent toujours la largeur.
- Chaque vue est posée sur un passe-partout gris moyen ; les trois carrés du
  menu **Afficher**, ou <kbd>F9</kbd>, les mettent sur du noir ou du blanc
  ([le fond](frame-view.md#le-fond)).
- Une vue avec de petits curseurs à côté de son numéro a des **réglages
  propres** : un réglage, un recadrage à la main, des masques ou une retouche à
  elle. Sa bulle d'aide dit lesquels (*Réglages propres : exposition +0.3*). Une
  vue seulement tournée n'a pas de marque : l'image le montre.
- Une vue marquée « poussiéreuse » a plus de défauts que les
  seuils : dans sa passe infrarouge, ou (N&B) en poussières retirées par
  le dernier export. Nettoyez la bande et numérisez cette vue à nouveau.
- Une vue marquée « floue ? » a moins de détails fins que 70 % de la
  médiane du rouleau : mise au point, bougé, ou image avec peu de détails
  (ciel, mur uni). Regardez-la à 100 %. Sa note est dans sa bulle d'aide
  et ses réglages ; elle ne compare que les vues d'un même rouleau.

- Une vue marquée « écart au rouleau » a été réglée à l'œil, et le rouleau a changé
  depuis : voir [plus bas](#une-vue-réglée-pendant-que-le-rouleau-grandit).

## Plusieurs vues à la fois

| Pour sélectionner | |
|---|---|
| une vue de plus, ou de moins | <kbd>Ctrl</kbd>+clic |
| toutes celles jusqu'à une vue | <kbd>Maj</kbd>+clic, ou <kbd>Maj</kbd> avec les flèches, <kbd>Début</kbd> ou <kbd>Fin</kbd> |
| toutes les vues | **Sélectionner** > **Tout sélectionner**, ou <kbd>Ctrl</kbd>+<kbd>A</kbd> |
| les autres, ou celles avec leurs réglages propres, en écart au rouleau, poussiéreuses, floues, écartées | le menu **Sélectionner** |
| de nouveau une seule | cliquez-la, ou <kbd>Échap</kbd> |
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
  [les leurs](exporting.md#bordures), à la place de celles du rouleau ;
- **Supprimer…** : une seule confirmation pour toutes.

Le panneau les règle alors, et passe en ambre : leurs numéros prennent la place de
**Tout le rouleau**, et un réglage que vous changez prend la même valeur sur chacune. De
retour à une seule vue sélectionnée, il règle à nouveau le rouleau entier. Le recadrage, son angle et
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
noms : exportez à nouveau le rouleau. Pas pendant une mesure, un export ou un
scan.

Seul l'ordre des vues change : des images vues du mauvais côté se corrigent par
[**Miroir**](crop.md). En ligne de commande :
[`plenka renumber`](other-commands.md#renumber--les-numéros-des-vues).

## Les réglages du rouleau et ceux d'une vue

L'endroit où vous êtes dit à qui sont les réglages, et le panneau l'écrit sous
son titre :

- sur la **planche**, **Tout le rouleau** : ce que font toutes les vues ;
- [plusieurs vues sélectionnées](#plusieurs-vues-à-la-fois), ces vues ;
- sur une [vue en grand](frame-view.md), ou avec un outil, **Vue N seule** : ce
  qu'elle fait autrement.

Le panneau est en ambre quand ce ne sont pas ceux de tout le rouleau. Une ligne
sous l'histogramme dit, pour le rouleau, la taille de l'image et les vues
qui ont des réglages propres ; pour une vue, ses
poussières, sa netteté et de combien elle penchait : survolez-les pour en
savoir plus. Le pied du panneau dit ce que fait le réglage actif, ou celui sur
lequel le pointeur s'arrête ; **Dans le guide** ouvre ici sa page.

![Les réglages propres d'une vue](images/frame-settings.webp)
*La vue 2 avec sa propre exposition : les réglages marqués d'un point sont ceux de la vue, les autres suivent le rouleau.*

Sur une vue, chaque réglage montre la valeur du rouleau. Le changer donne à la
vue la sienne : il passe en ambre, avec un point devant son nom, et une petite
marque sous un curseur montre où est la valeur du rouleau.

Le point devant un nom dit que le réglage est modifié, sur le rouleau comme sur
une vue. Un clic dessus (une flèche sous le pointeur) le remet à sa valeur par
défaut (celui d'une vue : à celle du rouleau) ; un double-clic sur le nom ou sur
le curseur aussi. Un **A** à cette place dit que la valeur est automatique,
mesurée sur le rouleau ; un clic la garde telle quelle, réglée à la main. Pour
garder sur une vue la valeur qu'elle a du rouleau, quoi que devienne celle-ci :
clic droit sur le nom, **Garder cette valeur pour la vue**. **Réinitialiser la
vue** (<kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>R</kbd>) remet tous ceux d'une vue.

Un petit trait sur le rail d'un curseur montre où est la valeur par défaut. Avec
<kbd>Maj</kbd> enfoncée, glisser change la valeur cinq fois plus lentement. Les
rails de l'exposition et de l'angle parcourent ce qui sert le plus ; tapez le
nombre, ou glissez-le, pour aller au-delà.

Chaque groupe est une section : cliquez son titre pour la replier, plenka s'en
souvient ; la flèche ronde du titre, présente quand quelque chose y est modifié,
remet tout le groupe. **Plus…** montre les réglages rarement utiles d'un
groupe, avec un point quand l'un d'eux est modifié. **Modifiés seulement** ne
laisse que les réglages modifiés, ceux de tous les groupes.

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

Une amorce, une mire ou une vue d'un autre film peut tirer tout le rouleau :
clic droit, **Ne pas compter dans le rouleau**. Elle reste rendue et exportée. Une
seule image inhabituelle en a rarement besoin : sur douze vues, une seule déplace
les autres de moins d'un dixième de diaph.

## L'histogramme

En haut du panneau, l'histogramme de l'aperçu de la vue sélectionnée
(celui du rouleau, de toutes ses vues, quand aucune ne l'est) : rouge,
vert et bleu, la luminance en trait ; gris pour le noir et blanc. Ses
coins du bas s'allument quand les ombres (à gauche) ou les hautes lumières
(à droite) sont écrêtées : survolez-les pour la part de pixels.
<kbd>F8</kbd> le masque ou l'affiche.

## Les réglages

Chaque option de [`plenka convert`](converting.md) qui change les positifs
a un réglage, par groupe. Les réglages n'apparaissent que pour le film
auquel ils s'appliquent (couleur, N&B, scans avec passe infrarouge).

| Groupe | Réglages |
|---|---|
| **Essentiel** | Exposition (auto ou en diaphs), Contraste, Point noir et Point blanc (négatifs : auto, ou réglés ; voir [la pipette](tone.md#points-noir-et-blanc--la-pipette)), Saturation, Balance (R, G, B en diaphs) |
| **Ton** | Courbe (voir [la courbe](tone.md#la-courbe)), Ton local, Clarté, Vignetage et Taille du vignetage (voir [le vignetage](tone.md#des-coins-plus-sombres--le-vignetage)), Épaule, Garder la teinte (couleur) |
| **Couleur** | Ombres et Hautes lumières (une balance à elles), Vibrance, Couleurs des diapositives, Couleurs délavées |
| **Film** | Film, Format de vue, Gamma du film, Base du film |
| **Géométrie** | Rotation, Angle, Miroir, Recadrage, Proportions, Redresser |
| **Détail** | Déflouter, Netteté, Grain, Bruit couleur |
| **Nettoyage** | Poussières (N&B, et couleur sans infrarouge), Infrarouge mm, Seuil infrarouge |

Sous **Plus…** : Écrêtage noir % et Écrêtage blanc % (**Ton**), Tons moyens
neutres (**Couleur**), Adapter les vues, Chaque vue seule et Niveau du noir
(**Film**), Netteté µm et Seuil de netteté (**Détail**), le détail des poussières
et les seuils de vue poussiéreuse (**Nettoyage**).

Ce que fait chacun est dit avec son option dans
[Convertir](converting.md#options) ; survoler le nom d'un réglage le dit
aussi.

Changer le recadrage, le redressement, le nettoyage infrarouge ou le
niveau du noir mesure à nouveau les vues, une fois le bouton de la souris
relâché.

## Copier des réglages

<kbd>Ctrl</kbd>+<kbd>C</kbd> copie les réglages propres de la vue
sélectionnée, <kbd>Ctrl</kbd>+<kbd>V</kbd> les colle sur les vues
sélectionnées (une image dessinée à la main n'est pas copiée). Pour donner
à plusieurs vues les réglages d'une seule, sélectionnez-la, puis les autres
avec elle, copiez et collez. La copie est le texte
`plenka.toml` de la vue : elle peut aussi être collée dans un éditeur de
texte, ou venir de là.

## Changements rapides au clavier

<kbd>1</kbd> à <kbd>5</kbd> rendent actif l'exposition, le contraste, le
point noir, le point blanc ou la saturation (ou cliquez sur le nom de
n'importe quel réglage) ; <kbd>Alt</kbd>+<kbd>Gauche</kbd> et
<kbd>Alt</kbd>+<kbd>Droite</kbd> passent au précédent ou au suivant.
<kbd>Alt</kbd>+<kbd>Haut</kbd> et <kbd>Alt</kbd>+<kbd>Bas</kbd> le changent
alors d'un pas, pour le rouleau ou la vue selon ce que montre le panneau
(dans la vue en grand, <kbd>Haut</kbd> et <kbd>Bas</kbd> seules), et
<kbd>Retour arrière</kbd> le remet.
La molette sur le réglage actif fait de même. Voir [Clavier et
souris](keyboard.md).
