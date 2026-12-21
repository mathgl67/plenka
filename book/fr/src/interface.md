# L'interface

```sh
plenka-gui 2026-014/     # un dossier de scans : 01.tiff, 02.tiff…
plenka-gui               # sans dossier : l'écran Numériser, pour un nouveau rouleau
```

La fenêtre a deux écrans, choisis en haut à gauche :

- **Rouleau** : la [table lumineuse](light-table.md) d'un rouleau
  numérisé, [ses vues une à une](frame-view.md), ses
  [informations](information.md), et l'[export](export.md) ;
- **Numériser** : [numériser un rouleau](scan-screen.md) dans le
  porte-film.

![La table lumineuse d'un rouleau](images/11-fr-roll.png)
*La table lumineuse : les vues du rouleau, et à droite les réglages de la vue 2.*

## La barre du haut

| | |
|---|---|
| **Rouleau**, **Numériser** | les deux écrans |
| le menu du rouleau | au nom du dossier du rouleau (**Ouvrir un rouleau…** avant qu'il y en ait un) : tapez le dossier et **Ouvrir**, ou **Parcourir…**, qui en crée aussi un pour un nouveau rouleau ; dessous, les rouleaux déjà ouverts. Les scans vont dans le rouleau ouvert |
| **Recalculer** | mesurer à nouveau chaque vue à partir des scans sur le disque, nouveaux compris, et refaire le rendu du rouleau |
| **Historique** | annuler, rétablir, et les versions des réglages gardées dans le rouleau (voir [Historique](information.md#historique)) |
| **?** | l'aide du clavier et de la souris (aussi <kbd>F1</kbd>), le rapport, la fenêtre Performances, le thème, l'accélération graphique et la langue |
| **Exporter les positifs** | écrire les positifs (voir [Exporter](export.md)) |
| **enregistré** | les réglages du rouleau sont sur le disque ; à côté, ce qui est mesuré ou rendu |
| **Taille** | la taille des vues sur la table lumineuse (ou <kbd>Ctrl</kbd>+molette) |
| soleil ou lune | passer au thème clair ou au thème sombre |

**Recalculer**, **Historique** et **Exporter les positifs** sont ceux de
l'écran Rouleau, et **Taille** celle de la table lumineuse : la barre ne
les montre que là.

**Arrêter**, à droite de la barre pendant que des vues sont mesurées ou
rendues (ou <kbd>Échap</kbd> sur la table lumineuse), arrête ce travail en
quelques dixièmes de seconde, même sur un grand scan. Les aperçus montrés
restent ; les vues pas encore mesurées indiquent *non mesurée* jusqu'à la
prochaine mesure (**Recalculer**, ou un réglage dont dépend la mesure).

**Rapport**, dans le menu **?**, ouvre une fenêtre avec ce que le travail a
dit : vues mesurées, vues poussiéreuses, fichiers écrits, erreurs.

**Performances**, dans le menu **?** (ou <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>P</kbd>),
montre le temps que prend le travail : les tâches en cours (une vue
mesurée, un aperçu, le rendu de la vue en grand, l'anneau, une vue
exportée), les dernières tâches en barres découpées en étapes (lecture du
scan, nettoyage infrarouge, redressement, ton local, grain… ; survolez une
étape pour son temps ; chaque genre de travail en cours a son **Arrêter**), et pour chaque étape le temps médian, le dixième le
plus lent et le temps par million de pixels. **Garder les statistiques**
(coché par défaut) ajoute le temps de chaque étape à un fichier par jour
dans le dossier de configuration de plenka (`perf/`), gardé 14 jours ;
**Ouvrir le dossier** les montre, **Copier le résumé** copie le tableau en
texte. Joints à un signalement de lenteur, ils disent où part le temps sur
votre machine.

Une erreur (un export qui a échoué, une vue illisible, un fichier qui n'a
pas pu être enregistré) s'affiche aussi dans un bandeau rouge sous la
barre du haut, jusqu'à **Fermer** ; **Rapport** ouvre le rapport. Tant que
des erreurs sont affichées, le titre du rapport est rouge et les compte.
L'erreur propre à une vue et celles des réglages s'affichent dans un cadre
rouge dans les réglages ; les avertissements (poussière, vue peu nette)
dans un cadre orange.

## Enregistrement

Il n'y a pas de bouton Enregistrer. Les réglages du rouleau vont dans
`plenka.toml` et ses informations dans `roll.toml`, dans le dossier du
rouleau, une seconde après le dernier changement (une fois le bouton de la
souris relâché), et quand la fenêtre se ferme ou qu'un autre rouleau
s'ouvre. La barre du haut affiche alors **enregistré**. `plenka convert`
lit les mêmes fichiers : la ligne de commande rend le rouleau exactement
comme l'interface le montre.

## Thème

L'interface est sombre ou claire. Au départ elle suit le système ; le
soleil ou la lune à droite de la barre du haut passe au thème clair ou au
thème sombre, et le menu **?** propose aussi **Comme le système**. Le
choix est gardé d'une fois sur l'autre. Le thème ne change que
l'interface, jamais les vues.

![Le thème clair](images/13-fr-light.png)
*Le thème clair.*

## Accélération graphique

Les filtres lents de la vue de l'image (déflouter, grain et bruit de
couleur, netteté) peuvent passer sur la carte graphique quand il y en a
une : Intel, AMD, Nvidia ou Apple, par Vulkan, Metal ou DirectX 12. Ses
valeurs diffèrent de celles du processeur d'environ un millionième, ce
qu'aucun écran ne montre. À la première ouverture de la carte, plenka
chronomètre chaque filtre sur la carte et sur le processeur (environ une
seconde) et ne garde la carte que pour ceux qu'elle fait plus vite : les
filtres du processeur sont rapides, et sur un processeur à beaucoup de
cœurs la carte n'en fait souvent aucun, alors que sur un portable à quatre
cœurs elle prend le grain. L'export se fait toujours sur le processeur :
les fichiers écrits restent les mêmes sur toute machine.

**Accélération graphique**, dans le menu **?** : **Auto** utilise la carte
si elle est utilisable, **Désactivée** laisse tout le travail au
processeur. Le choix est gardé d'une fois sur l'autre. La ligne en dessous
dit où se fait le travail : le nom de la carte et les filtres qu'elle
fait, ou pourquoi c'est le processeur. Une carte logicielle (comme llvmpipe) n'est jamais utilisée,
et si la carte échoue, le processeur reprend le travail. La variable
d'environnement `PLENKA_GPU=0` désactive aussi la carte, et la fenêtre
Performances montre le moteur de chaque étape (`cpu` ou `gpu`).

Sur le processeur, plenka se sert de ses instructions vectorielles (AVX2,
AVX-512) quand il les a, et tourne sur tout processeur 64 bits sinon ; les
fichiers sont les mêmes dans les deux cas. La fenêtre Performances les
nomme (**Instructions vectorielles**) ; `PLENKA_SIMD=scalar` (ou `avx2`) en
demande moins, pour comparer.

## Langue

L'interface est en anglais ou en français : la langue du système au
départ, puis celle choisie dans le menu **?**, gardée d'une fois sur
l'autre. Seul ce qui est affiché change : les clés et les valeurs écrites
dans `plenka.toml` et `roll.toml` restent en anglais, comme le rapport.
