# Garder des réglages, et s'en resservir

Un **préréglage**, ce sont des réglages gardés sous un nom : un rendu qui vous
plaît, pour n'importe quel rouleau. Il change les réglages qu'il contient et
laisse les autres : un préréglage de contraste et un de grain vont ensemble.

## S'en servir

1. Allez là où se règle ce à quoi il est destiné : la **planche**, pour les
   vues qui y sont sélectionnées, ou pour tout le rouleau sans sélection ; **Vue** pour une seule.
2. **Préréglages**, puis son nom. Ce qu'il contient s'affiche sous le pointeur ;
   la première ligne du menu dit ce qu'il va changer.

C'est fait aussitôt, et un seul <kbd>Ctrl</kbd>+<kbd>Z</kbd> l'annule.
**Avant/après** (<kbd>A</kbd>) montre la vue d'avant. Un préréglage déjà en
vigueur est marqué dans le menu.

Un message dit ce qui n'a pas changé :

- sur le rouleau entier, les vues qui ont leur propre valeur d'un réglage la
  gardent ;
- sur des vues, ce qui appartient au rouleau (le gamma du film, l'écrêtage) ne sert
  pas ;
- ni ce qui n'a pas de sens pour le film : la saturation, en noir et blanc.

plenka en propose cinq, dont aucun ne sert sans que vous le demandiez :

| | |
|---|---|
| **Doux**, **Contrasté**, **Noir et blanc dur** | le contraste et la clarté : l'un remplace l'autre |
| **Couleurs vives** | surtout les couleurs ternes |
| **Grain adouci** | moins de grain, moins de netteté ajoutée |

## En enregistrer un

1. Réglez un rouleau, ou une vue, à votre goût.
2. **Préréglages**, puis **Enregistrer ces réglages…**
3. Donnez-lui un nom, décochez ce qui n'est pas à garder, puis **Enregistrer**.

Les réglages changés sont listés, ceux du rouleau aussi sur une vue.
L'exposition, les points noir et blanc et les balances ne sont pas cochés : ils
conviennent rarement à un autre film. Le recadrage, les masques, la retouche,
le film et l'export ne vont jamais dans un préréglage.

Un nom déjà pris remplace ce préréglage : c'est aussi ainsi que l'on change ses
valeurs.

## Renommer, copier, retirer

**Préréglages**, puis **Gérer les préréglages…** : chacun, et ses réglages, que
l'on peut retirer un par un. Un préréglage retiré peut être remis jusqu'à la
fermeture de la fenêtre. Les rouleaux où il a servi ne changent pas : ils
gardent les valeurs, pas le nom. Ils sont enregistrés dans
[`presets.toml`](presets-file.md).

## En ligne de commande

```sh
plenka presets                                        # ceux qu'il y a
plenka convert 2026-014/ --preset "Soft"
plenka convert 2026-014/ --preset "Soft" --preset "Soft grain" --contrast 0
```

`--preset` passe devant les réglages du rouleau et derrière les autres options
données, et laisse `plenka.toml` tel quel. De plusieurs, le dernier l'emporte.
Ceux de plenka y portent leur nom anglais. `plenka scan-frames --convert` le
prend aussi.
