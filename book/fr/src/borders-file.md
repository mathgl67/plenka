# borders.toml : les bordures

Ce qu'est une bordure, et la fenêtre qui les règle, sont dans [Signer et encadrer les
positifs](signatures.md#bordures).

Elles sont enregistrées, dès qu'on les change, dans `borders.toml`, à côté de
[`recipes.toml`](recipes-file.md) dans le dossier de configuration de plenka.
Le fichier peut s'écrire à la main, [même
pendant que plenka est ouvert](recipes-file.md#changed-by-hand) :

```toml
["Tirage chaud"]
width = 6
color = "off-white"
bottom = 2
line = 0.9
line-color = "black"
rough = 40

["Filet seul"]
line = 0.4
```

Chaque table est une bordure, de son nom, entre guillemets s'il a une espace
(`none`, un nombre ou un nom avec `=` ne nomment rien : ils ont leur propre
sens). Les longueurs sont des pourcentages du petit côté de la photographie.

| Clé | Par défaut | |
|---|---|---|
| `width` | 0 | sur chaque côté, de 0 à 50 |
| `color` | `white` | `white` (blanc), `black` (noir), `gray` (gris), `off-white` (blanc cassé) ou `#rrggbb` |
| `bottom` | 0 | ajouté en bas, de 0 à 100 |
| `line` | 0 | l'épaisseur du filet autour de l'image, de 0 (aucun) à 10 |
| `line-color` | `black` | comme `color` |
| `gap` | 0 | entre l'image et le filet ; le filet reste dans `width`, sauf si elle est à 0 |
| `rough` | 0 | l'irrégularité du bord extérieur du filet, de 0 (droit) à 100 |

Les proportions du fichier ne sont pas celles d'une bordure : elles sont à la
[recette](recipes-file.md). Une fois le fichier là, il porte toutes les
bordures : celles que fournit plenka ne servent que sans lui, et y gardent
leur nom anglais, que l'interface traduit. `plenka borders` montre où il est,
et les liste.
