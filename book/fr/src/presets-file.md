# presets.toml : les préréglages

Ce qu'est un préréglage, et les fenêtres qui les enregistrent et les gèrent,
sont dans [Garder des réglages, et s'en resservir](presets.md).

Ils sont enregistrés, dès qu'on les change, dans `presets.toml`, à côté de
[`recipes.toml`](recipes-file.md) dans le dossier de configuration de plenka.
Le fichier peut s'écrire à la main, [même
pendant que plenka est ouvert](recipes-file.md#changed-by-hand) :

```toml
["Portra, doux"]
contrast = -0.1
shoulder = 0.5
vibrance = 0.15

[tirage]
curve = "0.2:0.16,0.8:0.86"
sharpen = 0.8
```

Chaque table est un préréglage, son nom celui de la table, entre guillemets
s'il a une espace. Les clés et les valeurs sont celles de
[`plenka.toml`](settings-file.md), et seulement celles-ci :

- ton : `exposure`, `contrast`, `black-point`, `white-point`, `black-clip`,
  `white-clip`, `curve`, `local`, `highlights`, `shadows`, `clarity`,
  `vignette`, `vignette-size`, `toning`,
  `shoulder`, `film-gamma`, `frame-exposure`,
  `adapt` ;
- couleur : `balance`, `balance-shadows`, `balance-highlights`, `saturation`,
  `vibrance`, `preserve-hue`, `neutral-mids`, `slide-color`, `restore` ;
- netteté et grain : `deblur`, `sharpen`, `sharpen-radius`,
  `sharpen-threshold`, `grain`, `color-noise` ;
- nettoyage : `ice-width`, `ice-threshold`, `dust`, `dust-size`,
  `dust-strength`, `dust-uniformity`, `dust-warn`, `dust-warn-specks`.

Une autre clé, ou une valeur que l'option refuse, est une erreur, dite avec sa
place ; l'interface laisse alors le fichier tel quel, et montre les préréglages
de plenka. Une fois le fichier là, il contient tous les préréglages : ceux de
plenka ne servent que sans lui. `plenka presets` montre où il est, et les
liste.
