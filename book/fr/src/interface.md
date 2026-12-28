# La fenêtre

```sh
plenka-gui 2026-014/     # un dossier de scans : 01.tiff, 02.tiff…
plenka-gui               # sans dossier : l'écran Numériser, pour un nouveau rouleau
```

La fenêtre a deux écrans, choisis en haut à gauche :

- **Rouleau** : la [table lumineuse](light-table.md) d'un rouleau
  numérisé, [ses vues une à une](frame-view.md), ses
  [informations](information.md), et son [export](export.md) ;
- **Numériser** : [numériser un rouleau](scan-screen.md) dans le
  porte-film.

![La table lumineuse d'un rouleau](images/light-table.webp)
*L'écran Rouleau : la table lumineuse, et les réglages du rouleau à droite.*

## La barre du haut

| | |
|---|---|
| **Rouleau**, **Numériser** | les deux écrans |
| le menu du rouleau | au nom du dossier du rouleau (**Ouvrir un rouleau…** avant qu'il y en ait un) : tapez le dossier et **Ouvrir** (**Nouveau rouleau** quand il n'existe pas encore), **Nouveau rouleau…** (un nom, et le dossier où le mettre), ou **Ouvrir un dossier de scans…** ; un dossier déposé sur la fenêtre s'ouvre aussi ; dessous, les rouleaux déjà ouverts, et **Recalculer** : mesurer à nouveau chaque vue à partir des scans sur le disque, nouveaux compris, et refaire le rendu du rouleau, **Renuméroter…** : [les numéros du négatif](light-table.md#renuméroter-les-vues), et **Protéger les scans…** : [les garder des dégâts du disque](protecting.md). Les scans vont dans le rouleau ouvert |
| **Historique** | les versions des réglages gardées dans le rouleau (voir [Historique](history.md#les-versions-précédentes)) |
| les deux flèches | [annuler et rétablir](history.md#annuler) |
| **?** | l'aide du clavier et de la souris (aussi <kbd>F1</kbd>), ce guide, le rapport, le [rapport pour le support](testing.md#5-enregistrer-le-rapport), la fenêtre Performances, la version |
| **enregistré** | les réglages du rouleau sont sur le disque ; à côté, ce qui est mesuré ou rendu |
| les trois carrés | le fond des images : gris moyen, noir, blanc (<kbd>F9</kbd>) |
| la roue dentée | les [préférences](#préférences) : thème, langue, taille de l'interface, carte graphique, statistiques |
| **Exporter…** | au bout à droite : l'onglet **Export**, qui écrit les positifs (voir [Exporter](export.md)) |

**Historique**, les flèches et **Exporter…** sont ceux de
l'écran Rouleau : la barre ne les montre que là.

Dessous, une seconde barre commence par **Table lumineuse** et **Vue en
grand** : où vous êtes dans le rouleau, et le passage de l'une à l'autre.

Sans rouleau ouvert, la fenêtre montre ceux déjà ouverts, chacun avec sa
première vue : cliquez-en un pour l'ouvrir.

**Arrêter**, à droite de la barre pendant que des vues sont mesurées ou
rendues (ou <kbd>Échap</kbd> sur la table lumineuse), arrête ce travail en
quelques dixièmes de seconde, même sur un grand scan. Les aperçus montrés
restent ; les vues pas encore mesurées indiquent *non mesurée* jusqu'à la
prochaine mesure (**Recalculer**, ou un réglage dont dépend la mesure).

## Le rapport et les erreurs

**Rapport**, dans le menu **?**, ouvre une fenêtre avec ce que le travail a
dit : vues mesurées, vues poussiéreuses, fichiers écrits, erreurs.

Une erreur (un export qui a échoué, une vue illisible, un fichier qui n'a
pas pu être enregistré) s'affiche aussi dans un bandeau rouge sous la
barre du haut, jusqu'à **Fermer** ; **Rapport** ouvre le rapport. Tant que
des erreurs sont affichées, le titre du rapport est rouge et les compte.
L'erreur propre à une vue et celles des réglages s'affichent dans un cadre
rouge dans les réglages ; les avertissements (poussière, vue peu nette)
dans un cadre orange.

La fenêtre **Performances**, dans le menu **?** aussi, montre le temps que
prend le travail : voir [La vitesse](performance.md).

## Enregistrement

Il n'y a pas de bouton Enregistrer. Les réglages du rouleau vont dans
`plenka.toml` et ses informations dans `roll.toml`, dans le dossier du
rouleau, une seconde après le dernier changement (une fois le bouton de la
souris relâché), et quand la fenêtre se ferme ou qu'un autre rouleau
s'ouvre. La barre du haut affiche alors **enregistré**. `plenka convert`
lit les mêmes fichiers : la ligne de commande rend le rouleau exactement
comme l'interface le montre.

## Préférences

La roue dentée, à droite de la barre du haut, contient ce qui est à vous et
non au rouleau. C'est gardé d'une fois sur l'autre, comme l'onglet montré,
les groupes repliés, la taille des vues de la table lumineuse et la largeur
du panneau latéral (faites glisser son bord).

![Le menu de la roue dentée](images/preferences.webp)
*Les préférences, dans le menu de la roue dentée.*

### Thème

L'interface est sombre ou claire. Au départ elle suit le système (**Comme le
système**) ; **Clair** et **Sombre** la fixent. Le thème ne change que
l'interface, jamais les vues.

![Le thème clair](images/light-theme.webp)
*Le thème clair.*

### Langue

L'interface est en anglais ou en français : la langue du système au
départ, puis celle choisie. Seul ce qui est affiché change : les clés et les valeurs écrites
dans `plenka.toml` et `roll.toml` restent en anglais, comme le rapport.

### Taille de l'interface

Les textes et les boutons à 90, 100, 110, 125 ou 150 %, en plus de l'échelle
du système ; aussi <kbd>Ctrl</kbd>+<kbd>+</kbd>, <kbd>Ctrl</kbd>+<kbd>-</kbd>
et <kbd>Ctrl</kbd>+<kbd>0</kbd> (100 %). La plus petite fenêtre grandit avec
elle.

### Carte graphique, statistiques

Voir [La vitesse](performance.md).
