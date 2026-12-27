# La vitesse

## Voir où passe le temps

La fenêtre **Performances**, dans le menu **?** (ou <kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>P</kbd>),
montre le temps que prend le travail : les tâches en cours (une vue
mesurée, un aperçu, le rendu de la vue en grand, les variantes, une vue
exportée), les dernières tâches en barres découpées en étapes (lecture du
scan, nettoyage infrarouge, redressement, ton local, grain… ; survolez une
étape pour son temps ; chaque genre de travail en cours a son **Arrêter**), et pour chaque étape le temps médian, le dixième le
plus lent et le temps par million de pixels. **Garder les statistiques**
(coché par défaut) ajoute le temps de chaque étape à un fichier par jour
dans le dossier de configuration de plenka (`perf/`), gardé 14 jours ;
**Ouvrir le dossier** les montre, **Copier le résumé** copie le tableau en
texte. Joints à un signalement de lenteur, ils disent où part le temps sur
votre machine.

## Le temps d'un scan

C'est le scanner qui donne le rythme, selon le nombre de lignes : la
résolution multipliée par la longueur de la vue. Pour comparer avec un
autre logiciel, prenez les mêmes réglages dans les deux :

- Le **nettoyage infrarouge** numérise chaque vue une seconde fois : il
  faut environ deux fois plus de temps. Il est activé par défaut pour le
  film couleur.
- Les **Échantillons** (`--samples N`) relisent chaque ligne N fois : N
  fois plus long.
- Une **résolution** plus haute lit plus de lignes.

Les fichiers d'une vue sont écrits, et ses poussières mesurées, pendant que
le scanner passe à la vue suivante. La fenêtre Performances montre les
deux : **scan** (l'attente de la lampe et du chariot, le transfert, `host`
pour le temps propre à l'ordinateur ; `ir-` pour la passe infrarouge) et
**scan écrit**.

## La carte graphique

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

**Accélération graphique**, dans le menu de la roue dentée : **Auto** utilise la carte
si elle est utilisable, **Désactivée** laisse tout le travail au
processeur. Le choix est gardé d'une fois sur l'autre. La ligne en dessous
dit où se fait le travail : le nom de la carte et les filtres qu'elle
fait, ou pourquoi c'est le processeur. Une carte logicielle (comme llvmpipe) n'est jamais utilisée,
et si la carte échoue, le processeur reprend le travail. La variable
d'environnement `PLENKA_GPU=0` désactive aussi la carte, et la fenêtre
Performances montre le moteur de chaque étape (`cpu` ou `gpu`).

## Le processeur

plenka se sert, sur le processeur, de ses instructions vectorielles (AVX2,
AVX-512) quand il les a, et tourne sur tout processeur 64 bits sinon ; les
fichiers sont les mêmes dans les deux cas. La fenêtre Performances les
nomme (**Instructions vectorielles**) ; `PLENKA_SIMD=scalar` (ou `avx2`) en
demande moins, pour comparer.
