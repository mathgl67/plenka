# recipes.toml : les recettes d'export

Ce qu'est une recette, et la fenêtre qui les règle, sont dans [Exporter les
positifs](exporting.md#recettes).

Les recettes sont enregistrées, dès qu'on les change, dans `recipes.toml`
dans le dossier de configuration de plenka (`~/.config/plenka/` sous Linux,
`~/Library/Application Support/plenka/` sous macOS, `%APPDATA%\plenka\`
sous Windows) ; `plenka recipes` montre où, et les liste. Le fichier peut
s'écrire à la main :

```toml
default = ["tiff"]

[tiff]
format = "tiff"

[web]
folder = "jpeg-1920"
format = "jpeg"
size = 1920
quality = 90

[tirages]
format = "tiff"
bits = 16
color-space = "adobe-rgb"
name = "{number}-{frame}-tirage"

[carre]
format = "jpeg"
size = 1080
ratio = "1:1"
```

Chaque table est une recette, de son nom. Ses clés : `folder` (le nom de
la recette s'il n'est pas donné), `format` (`tiff`, `jpeg`, `dng`), `size`
(pixels, grand côté), `quality` (92), `bits` (16), `color-space` (`srgb`,
`adobe-rgb`, `prophoto`), `compression` (`lossless`, `none`), `name`,
`ratio` (le `L:H` du fichier, `free` s'il n'est pas donné) et `turn`
(`false` : les proportions prises telles quelles, pas tournées comme
l'image). `default` liste les recettes exportées par défaut.

`signature`, dans les fichiers de plenka 0.4.0, nomme une de
[`signatures.toml`](signatures-file.md) : la recette signe avec elle les
rouleaux qui n'en choisissent pas. Les rouleaux choisissent maintenant
[la leur](signatures.md#signatures-et-filigranes), et leur bordure.

Une fois le fichier là, il porte toutes les recettes : celles que fournit
plenka ne servent que sans lui.

## Modifié pendant que plenka est ouvert {#changed-by-hand}

`recipes.toml`, [`signatures.toml`](signatures-file.md),
[`borders.toml`](borders-file.md), [`presets.toml`](presets-file.md) et
`curves.toml` peuvent être modifiés pendant que plenka est ouvert :

- Quand vous revenez sur sa fenêtre, plenka relit ceux qui ont changé, et le
  dit.
- Si les deux côtés ont changé, plenka demande avant d'enregistrer. **Relire le
  fichier** prend le fichier : ce que vous avez changé dans plenka est à
  refaire. **Remplacer le fichier** garde ce qui est dans plenka : ce qui a été
  modifié dans le fichier est perdu. **Annuler** n'écrit rien, et plenka
  redemande au prochain changement.
- Un fichier qui ne se lit pas, un crochet oublié par exemple, n'est jamais
  remplacé. Le rapport (menu **?**) dit ce qui ne va pas.
