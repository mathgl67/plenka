# Le fichier de réglages : plenka.toml

Les réglages d'un rouleau sont gardés dans `plenka.toml`, à côté de ses
scans, pour que le rouleau soit rendu de la même façon à chaque fois : par
l'interface, qui l'écrit, et par `plenka convert`, qui le lit (ou un autre
fichier donné avec `--settings`).

Les clés sont les [options de convert](converting.md#options) sans leur
`--` ; `[frames.N]` porte ce que la vue N fait autrement (N est le numéro
dans le nom de son fichier) :

```toml
contrast = 0.1
rotate = "auto"
export = ["tiff", "web"]            # une option donnée plusieurs fois
dust = true                         # un interrupteur
frame-size = "half"                 # le format du rouleau, pour le recadrage
ratio = "3:2"                       # les proportions des images
film = "negative"                   # ou "slide" (diapositives)

[frames.7]
exposure = 1.2   # cette vue seulement
rotate = 180
ratio = "free"   # recadrée à la main, toutes proportions
dust = false
```

Il peut être modifié à la main : l'interface garde ses commentaires et son
ordre.

## Quelle valeur l'emporte

De la plus faible à la plus forte :

1. les valeurs par défaut ;
2. les réglages du rouleau dans le fichier ;
3. les [`--preset`](presets.md#en-ligne-de-commande) de la ligne de commande ;
4. ses autres options ;
5. les valeurs propres d'une vue dans `[frames.N]`.

## Les réglages propres d'une vue

Une vue peut régler son rendu :

| | Clés |
|---|---|
| Ton | `exposure`, `contrast`, `black-point`, `white-point`, `shoulder`, `curve`, `local`, `highlights`, `shadows`, `clarity`, `vignette`, `vignette-size`, `toning` |
| Couleur | `balance`, `balance-shadows`, `balance-highlights`, `saturation`, `vibrance`, `preserve-hue`, `slide-color` |
| Géométrie | `crop`, `picture`, `ratio`, `angle`, `perspective`, `stretch`, `deskew`, `rotate`, `mirror` |
| Netteté et grain | `grain`, `color-noise`, `deblur`, les options `sharpen` |
| Nettoyage | les options `ice` et `dust`, `retouch` (ses [retouches](retouch.md)) |
| Une partie de l'image | `zone` (ses [masques](masks.md)) |
| Export | `signature` (une de [`signatures.toml`](signatures-file.md), ou `none`), `border` (une de [`borders.toml`](borders-file.md), les valeurs mêmes d'une bordure comme `"width=5,color=black"`, ou `none`) |

Le reste (l'analyse du rouleau, les sorties) appartient au rouleau, comme
`frame-size` et `film`.

`perspective-lines`, aussi propre à une vue, garde les
[lignes tracées](crop.md#redresser-un-bâtiment) pour les reprendre : la
conversion ne lit que `perspective`, `stretch` et `angle`.

`reject = true`, aussi propre à une vue, l'écarte de ce qui est écrit ; elle
compte toujours dans l'analyse du rouleau ([vues écartées](light-table.md)).
`uncounted = true` fait l'inverse : écrite, mais hors de l'analyse.

`reference`, écrite par l'interface, garde l'analyse du rouleau sur laquelle une vue
a été [réglée](scan-rolls.md#une-vue-réglée-pendant-que-le-rouleau-grandit) ;
`plenka convert` la lit aussi. Retirez la ligne et la vue suit le rouleau.

`export` nomme les [recettes](exporting.md#recettes) du rouleau. `format`,
`resize`, `extra`, `color-space`, `output-depth`, `compression` et
`jpeg-quality` ne valent que pour `plenka convert -o` : l'export les prend dans
ses recettes.

## Erreurs

Une clé qui n'est pas une option, ou une valeur que l'option refuse,
arrête la conversion en indiquant sa place dans le fichier.

## Historique

L'interface garde les versions précédentes du fichier dans
`.plenka/history/` : voir [Historique](history.md#les-versions-précédentes).
