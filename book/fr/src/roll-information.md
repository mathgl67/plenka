# Informations du rouleau : roll.toml

Ce que l'on sait du rouleau va dans un `roll.toml` facultatif à côté des
scans (ou un fichier donné avec `--roll`). L'[étape
**Infos**](information.md) de l'interface l'édite ; il peut aussi être
écrit à la main.

Chaque champ est facultatif. `[frames.N]` (N = le numéro à la fin du nom
du scan) ajoute ou remplace des champs pour une vue, et sa note et ses
détails s'impriment sous cette vue sur la planche contact.

```toml
lang        = "fr"                       # libellés de la planche : "en" (défaut) ou "fr"
number      = "2026-014"                 # numéro des négatifs, comme titre
description = "Vacances à la maison, été"
location    = "Ardèche"
author      = "…"
shot        = "2026-07-12 / 2026-07-20"
format      = "135 demi-format"
camera      = "Olympus Pen F"
lenses      = ["F.Zuiko 38 mm f/1.8", "G.Zuiko 25 mm f/4"]
filters     = ["jaune", "orange"]
film        = "Ilford HP5+"
ei          = 400
developer   = "Rodinal"
dilution    = "1+50"
time        = "11 min"
temperature = "20 °C"
agitation   = "10 s / min"
developed   = 2026-08-02
lab         = "…"
note        = "…"

[frames.12]
note     = "La vache, au crépuscule"
lens     = "F.Zuiko 38 mm f/1.8"
filters  = ["orange"]                    # [] = sans filtre
aperture = "f/2.8"
speed    = "1/30"
location = "Col de l'Escrinet"           # aussi : camera, ei, shot
```

Une vue reçoit l'objectif ou le filtre du rouleau seulement quand le
rouleau n'en liste qu'un ; s'il y en a plusieurs, dites lequel dans
`[frames.N]`.

## Dans les positifs

Les mêmes informations vont dans chaque positif (TIFF, JPEG, DNG) en XMP,
que Lightroom, darktable, digiKam ou exiftool lisent, avec ou sans
planche contact :

- titre : numéro / vue ;
- description : la description et la note de la vue ;
- créateur : l'auteur ;
- mots-clés : le film et le format ;
- lieu, appareil, objectif, ouverture, vitesse, et l'indice d'exposition (`ei`) comme ISO ;
- date de prise de vue, quand `shot` est une seule date.

Le film, les filtres et le développement vont dans l'espace de noms XMP
propre à plenka.

Ce qu'un appareil écrirait y va aussi en EXIF, pour les visionneuses et les
galeries de téléphone qui ne lisent rien d'autre : appareil, objectif,
ouverture, vitesse, ISO, auteur, description, et la date quand `shot` est un
jour entier (l'EXIF la montre alors à minuit). Dans un DNG, l'appareil n'est
que dans le XMP : les logiciels de développement choisissent leur profil de
couleur d'après celui de l'EXIF.
