# Le panneau des réglages

Le panneau de droite, sur la [planche](light-table.md) et sur une [vue en
grand](frame-view.md) : l'histogramme, puis les réglages, par groupe.

## Les réglages du rouleau et ceux d'une vue

La sélection dit à qui sont les réglages, et le panneau l'écrit sous son titre :

- aucune vue sélectionnée, **Tout le rouleau** : ce que font toutes les vues ;
- une vue sélectionnée sur la planche, ou [en grand](frame-view.md), **Vue N seule** : ce
  qu'elle fait autrement ;
- [plusieurs vues sélectionnées](light-table.md#plusieurs-vues-à-la-fois), ces vues.

Pour revenir au rouleau entier, sur la [planche](light-table.md) : **Tout le rouleau** en haut
du panneau, <kbd>Échap</kbd>, ou un clic à côté des vues.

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

Devant le nom d'un réglage :

- **un point** : il est modifié, sur le rouleau comme sur une vue. Un clic dessus
  (une flèche sous le pointeur) le remet à sa valeur par défaut, ou, sur une
  vue, à celle du rouleau. Un double-clic sur le nom ou sur le curseur aussi ;
- un **A** : sa valeur est automatique, mesurée sur le rouleau. Un clic la garde
  telle quelle, réglée à la main.

Pour garder sur une vue la valeur qu'elle a du rouleau, quoi que devienne
celle-ci : clic droit sur le nom, **Garder cette valeur pour la vue**.
**Réinitialiser la vue** (<kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>R</kbd>) ramène tous
ceux d'une vue à ceux du rouleau.

Un petit trait sur le rail d'un curseur montre où est la valeur par défaut. Avec
<kbd>Maj</kbd> enfoncée, glisser change la valeur cinq fois plus lentement. Les
rails de l'exposition et de l'angle parcourent ce qui sert le plus ; tapez le
nombre, ou glissez-le, pour aller au-delà.

Chaque groupe est une section : cliquez sur son titre pour la replier, plenka s'en
souvient ; la flèche ronde du titre, présente quand quelque chose y est modifié,
remet tout le groupe. **Plus…** montre les réglages rarement utiles d'un
groupe, avec un point quand l'un d'eux est modifié. **Modifiés seulement** ne
laisse que les réglages modifiés, ceux de tous les groupes.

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
| **Ton** | Courbe (voir [la courbe](tone.md#la-courbe)), Ton local, Hautes lumières et Ombres (voir [hautes lumières et ombres](tone.md#un-ciel-pâle-un-coin-sombre--hautes-lumières-et-ombres)), Clarté, Vignetage et Taille du vignetage (voir [le vignetage](tone.md#des-coins-plus-sombres--le-vignetage)), Épaule, Garder la teinte (couleur), Virage (noir et blanc : voir [le virage](black-and-white.md#le-virage)), Égaliser les vues |
| **Couleur** | Ombres et Hautes lumières (une balance à elles), Vibrance, Couleurs des diapositives, Couleurs délavées |
| **Film** | Film, Format de vue, Gamma du film, Base du film |
| **Géométrie** | Rotation, Angle, Miroir, Recadrer, Proportions, Redresser |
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
La molette sur un réglage fait de même avec <kbd>Ctrl</kbd> enfoncée. Voir [Clavier et
souris](keyboard.md).
