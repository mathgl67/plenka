# La fenêtre

```sh
plenka-gui 2026-014/     # un dossier de scans : 01.tiff, 02.tiff…
plenka-gui               # sans dossier : Numériser, pour un nouveau rouleau
```

La colonne de gauche suit le travail, de haut en bas. Une seule étape
est allumée à la fois, et le panneau de droite est le sien :

| | |
|---|---|
| **Numériser** | [numériser un rouleau](scan-screen.md) dans le porte-film |
| **Planche** | [toutes les vues du rouleau](light-table.md), et les réglages qu'elles partagent |
| **Vue** | [une vue en grand](frame-view.md), et ses propres réglages |
| **Recadrer**, **Masques**, **Retoucher**, **Tirage**, **Variantes** | [les outils](frame-view.md#les-outils), chacun sur une vue |
| **Infos** | [ce que l'on sait](information.md) du rouleau et de ses vues |
| **Exporter** | [écrire les positifs](export.md) |

Sous son titre, le panneau dit ce qu'il règle : **Tout le rouleau**, ou, en ambre,
les vues dont il s'agit. C'est la sélection qui le décide : une vue sélectionnée, les siens ; aucune, ceux du rouleau.

Un nombre sur **Numériser** ou **Exporter** est le travail en cours là : passez à
une autre étape en attendant.

![La planche d'un rouleau](images/light-table.webp)
*La planche : les vues du rouleau, et leurs réglages à droite.*

## La barre {#la-barre-du-haut}

| | |
|---|---|
| le menu du rouleau | au nom de son dossier (**Ouvrir un rouleau…** avant qu'il y en ait un) : [ouvrir un rouleau, et ce qui le concerne tout entier](#le-menu-du-rouleau) |
| les deux flèches | [annuler et rétablir](history.md#annuler) |
| au milieu | ce dont l'étape a besoin : [la sélection](light-table.md#plusieurs-vues-à-la-fois) sur la planche, [l'affichage](frame-view.md#la-barre) sur une vue |
| à droite | **enregistré** : les réglages du rouleau sont sur le disque ; ou ce qui est mesuré ou rendu |

### Le menu du rouleau

Pour ouvrir un rouleau :

- tapez son dossier, puis **Ouvrir** (**Nouveau rouleau** quand il n'existe
  pas encore) ;
- **Nouveau rouleau…** demande un nom, et le dossier où le mettre ;
- **Ouvrir un dossier de scans…** en ouvre un qui existe ; un dossier déposé
  sur la fenêtre s'ouvre aussi ;
- **Importer des images…** en fait un d'[images déjà scannées](importing.md) ;
- les rouleaux déjà ouverts sont dessous.

Sans rouleau ouvert, la fenêtre montre ceux déjà ouverts, chacun avec sa
première vue : cliquez sur l'un d'eux pour l'ouvrir.

Pour le rouleau ouvert, celui où vont les scans :

- **Recalculer** mesure à nouveau chaque vue à partir des scans sur le disque,
  nouveaux compris, et refait le rendu du rouleau ;
- **Renuméroter…** donne aux vues [les numéros du
  négatif](light-table.md#renuméroter-les-vues) ;
- **Protéger les scans…** [les protège des défaillances du disque](protecting.md) ;
- **Historique** montre les [versions des
  réglages](history.md#les-versions-précédentes) gardées dans le rouleau.

### Au pied de la colonne

| | |
|---|---|
| **?** | les [touches](keyboard.md) (aussi <kbd>F1</kbd>), la [liste des actions](keyboard.md#chercher-une-action) (<kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>P</kbd>), ce guide, le rapport, le [rapport pour le support](testing.md#5-enregistrer-le-rapport), la fenêtre Performances, la version |
| la roue dentée | les [préférences](#préférences) : thème, langue, taille de l'interface, carte graphique, notifications, statistiques, touches |

### Arrêter un travail

**Arrêter**, à droite de la barre pendant que des vues sont mesurées ou
rendues (ou <kbd>Échap</kbd> sur la planche), arrête ce travail en
quelques dixièmes de seconde, même sur un grand scan. Les aperçus montrés
restent ; les vues pas encore mesurées indiquent *non mesurée* jusqu'à la
prochaine mesure (**Recalculer**, ou un réglage dont dépend la mesure).

## Le rapport et les erreurs

**Rapport**, dans le menu **?**, ouvre une fenêtre avec ce que le travail a
dit : vues mesurées, vues poussiéreuses, fichiers écrits, erreurs.

Une erreur (un export qui a échoué, une vue illisible, un fichier qui n'a
pas pu être enregistré) s'affiche aussi dans un bandeau rouge sous la
barre, jusqu'à **Fermer** ; **Rapport** ouvre le rapport. Tant que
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
s'ouvre. La barre affiche alors **enregistré**. `plenka convert`
lit les mêmes fichiers : la ligne de commande rend le rouleau exactement
comme l'interface le montre.

## Préférences

La roue dentée, au pied de la colonne de gauche, contient ce qui est à vous et
non au rouleau. C'est gardé d'une fois sur l'autre, comme
les groupes repliés, la taille des vues de la planche et la largeur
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

### Notifications

Désactivées au départ. **Prévenir à la fin d'un scan ou d'un export** affiche une
notification du bureau pour un travail de plus de 20 secondes (un aperçu aussi) qui se
termine, bien ou mal, pendant qu'une autre fenêtre est devant ; pas pour ce que vous avez
arrêté vous-même. Sous macOS, elle vient au nom de l'Éditeur de script ; sous Windows, il
n'y en a pas : le bouton de la fenêtre s'allume dans la barre des tâches.

### Carte graphique, statistiques

Voir [La vitesse](performance.md).
