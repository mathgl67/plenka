# signatures.toml : les signatures

Ce qu'est une signature, et la fenêtre qui les règle, sont dans [Signer et encadrer les
positifs](signatures.md#signatures-et-filigranes).

Elles sont enregistrées, dès qu'on les change, dans `signatures.toml`, à
côté de [`recipes.toml`](recipes-file.md) dans le dossier de configuration
de plenka. Le fichier peut s'écrire à la main, [même
pendant que plenka est ouvert](recipes-file.md#changed-by-hand) :

```toml
[petite]
text = """
© {year} {author}
{film} · {camera}"""
anchor = "bottom-right"
size = 3.5
margin = [2.5, 2.5]
opacity = 70
color = "auto"

[manuscrite]
image = "signature.png"
anchor = "bottom-left"
size = 10

[epreuve]
text = "Épreuve"
tile = true
angle = -30
opacity = 30
```

Chaque table est une signature, de son nom (`none` est pris : c'est
l'absence de signature). Les longueurs sont des pourcentages du petit côté
de la photographie.

| Clé | Par défaut | |
|---|---|---|
| `text` | `© {author}` | ses lignes et ses champs |
| `image` | | un PNG dessiné à la place du texte |
| `font` | Inter | un fichier `.ttf` ou `.otf` |
| `anchor` | `bottom-right` | `top-left`, `top`, `top-right`, `left`, `center`, `right`, `bottom-left`, `bottom`, `bottom-right` |
| `place` | `photo` | `photo`, ou `border` : une légende dans la [bordure](signatures.md#bordures), sous la photographie (`anchor` en bas) ou au-dessus (en haut) ; `tile`, `shadow` et la marge du haut ne servent alors pas. Sur la photographie là où il n'y a pas de bordure assez large |
| `size` | 3.5 (image : 10) | la hauteur d'une ligne, ou de l'image, de 0.5 à 100 |
| `margin` | 2.5 | depuis les bords, de 0 à 40 : un nombre, ou `[côté, haut ou bas]` |
| `angle` | 0 | degrés, positif dans le sens des aiguilles d'une montre |
| `opacity` | 70 | pour cent |
| `color` | `auto` (image : `own`) | `auto`, `own` (celle de l'image) ou `#rrggbb` |
| `shadow` | `true` | une ombre douce |
| `tile` | `false` | répétée sur toute la photographie ; `anchor` et `margin` ne servent alors pas |
| `gap` | 15 | entre les marques répétées |

Une image ou une police donnée sans dossier est cherchée à côté du fichier.
Une signature trop large pour une photographie est réduite pour y tenir.

Les champs sont les clés de [`roll.toml`](roll-information.md) (`{author}`,
`{film}`, `{camera}`, `{lens}`, `{location}`, `{number}`…), les valeurs
propres à la vue d'abord, et `{frame}` (le numéro de la vue), `{roll}` (le
nom du dossier) et `{year}` (l'année de `shot`, sinon de `developed`).
