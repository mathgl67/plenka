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

| | Interface (**Avancé**) | Option |
|---|---|---|
| un défaut plus large | augmentez **Infrarouge mm** | `--ice-width` |
| des défauts plus pâles | baissez **Seuil infrarouge** | `--ice-threshold` |
| du détail réparé à tort | augmentez **Seuil infrarouge** | |
| aucune réparation | | `--no-ice` |

Certains défauts restent : voir [ce que voit le nettoyage
infrarouge](infrared.md).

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

Les marques plus grandes sont laissées telles quelles : retouchez-les dans
un logiciel de photo.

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
