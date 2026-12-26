# Retirer poussières et rayures

D'abord, nettoyez le film : une soufflette et une brosse antistatique avant
chaque lot, le porte-film aussi (ceux d'Epson ramassent la poussière). Ce
qui n'est pas sur le film n'a pas à être réparé.

## Film couleur et diapositives : l'infrarouge

Cochez **Nettoyage infrarouge** avant de numériser, ou donnez `--ice` :

```sh
plenka scan-frames --film color --ice -o 2026-014/
```

Chaque vue reçoit une seconde passe, en infrarouge, gardée à côté de son
scan (`01-ir.tiff`). Il n'y a rien d'autre à faire : la conversion la trouve
et répare les défauts. On ne peut pas l'ajouter plus tard sans numériser à
nouveau.

S'il reste quelque chose, ou si du détail est pris pour de la poussière :

| | Interface (**Nettoyage**) | Option |
|---|---|---|
| un défaut plus large | augmentez **Infrarouge mm** | `--ice-width` |
| des défauts plus pâles | baissez **Seuil infrarouge** | `--ice-threshold` |
| du détail réparé à tort | augmentez **Seuil infrarouge** | |
| aucune réparation | | `--no-ice` |

### Voir ce qui est réparé

**Poussières** (<kbd>D</kbd>), dans la vue agrandie, couvre en magenta tout ce que
le nettoyage infrarouge répare, la fine marge autour de chaque défaut comprise.
Changez **Seuil infrarouge** : les marques suivent, une fois la vue mesurée à
nouveau. Un poil sans marque demande un seuil plus bas, des branches ou des
lettres en magenta un seuil plus haut.

Certains défauts restent : voir [ce que voit le nettoyage
infrarouge](infrared.md), et [retouchez-les à la main](retouch.md).

## Couleur sans infrarouge : les petits points

Certains scanners n'ont pas d'infrarouge (le Perfection 1650), et un ancien
scan peut ne pas avoir de passe infrarouge. Cochez **Poussières** (groupe
**Nettoyage**), ou donnez `--dust` :

```sh
plenka convert 2026-014/ --dust
```

C'est désactivé par défaut, et bien moins complet que l'infrarouge. Sont
retirés les points blancs (sombres sur une diapositive) de 0,15 mm au plus,
sur les zones unies comme un ciel ou un mur. Sur nos rouleaux d'essai,
environ un point visible sur quatre a été trouvé, et environ 95 % de ce qui
a été retiré était bien de la poussière. Les poils, les rayures et les
poussières posées sur du détail restent : [retouchez-les à la
main](retouch.md). Regardez le résultat à 100 %.

Quand la vue a une passe infrarouge, c'est elle qui fait le travail et
`--dust` est ignoré.

## Noir et blanc : les points de poussière

L'argent bloque l'infrarouge : le film noir et blanc se nettoie donc sur
l'image elle-même. Cochez **Poussières** (groupe **Nettoyage**), ou donnez
`--dust`.

```sh
plenka convert 2026-015/ --dust
```

plenka cherche de petits points clairs qui se détachent d'un entourage uni.

> [!WARNING]
> Regardez le résultat à 100 %. Dans un détail fin et clair, comme des
> feuilles au soleil devant un sous-bois sombre, certains reflets peuvent
> être pris pour des poussières. Désactivez-le pour cette vue, ou relevez
> le seuil (`--dust-strength`).

Les marques plus grandes sont laissées telles quelles : [retouchez-les
à la main](retouch.md).

Les films chromogènes (Ilford XP2) n'ont pas d'argent : voir [Travailler en
noir et blanc](black-and-white.md#les-films-sans-argent).

## Les vues à numériser à nouveau

Avec `--ice`, la passe infrarouge de chaque vue est mesurée juste après sa
numérisation, et une vue avec trop de défauts (`--dust-warn`) est signalée
aussitôt. À la fin, `scan-frames` liste les vues poussiéreuses avec la
commande `plenka scan` qui numérise chacune à nouveau : nettoyez la bande
(soufflette, brosse antistatique) et lancez-la. Les vues N&B sont mesurées
par `--dust` pendant la conversion.

La mesure est un repère, pas un compte : elle bouge de quelques dixièmes
de pour cent entre deux scans de la même vue, et est un peu plus haute à
basse résolution.

Sur la table lumineuse, une telle vue est marquée **poussiéreuse**.
