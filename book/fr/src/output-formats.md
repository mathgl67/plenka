# Formats de sortie

| Format | |
|---|---|
| **TIFF** | 8 ou 16 bits (`--output-depth`), avec un profil ICC : sRGB, Adobe RGB ou ProPhoto en couleur, gris en N&B |
| **JPEG** | 8 bits, avec les mêmes profils ICC ; qualité `--jpeg-quality` (92) |
| **DNG** | DNG linéaire du positif *avant* la courbe de tons, pour les dérawtiseurs |

Une [recette](export.md#recettes) d'export les règle pour ses positifs ;
les options ci-dessous sont celles de `plenka convert -o`. Chaque positif
porte les informations du rouleau en XMP : voir [roll.toml](roll-information.md#dans-les-positifs).

## DNG

Le DNG (LinearRaw, 16 bits) contient le positif avec la base du film, la
balance, le nettoyage infrarouge ou des poussières, la rotation et le
miroir appliqués, mais sans épaule, sans netteté et sans courbe de sortie.
L'exposition automatique est enregistrée comme BaselineExposure, avec un
diaph de marge au-dessus du point blanc : Lightroom, darktable ou
RawTherapee l'ouvrent comme un fichier raw, avec toute la latitude. Les
outils qui ignorent BaselineExposure, comme ImageMagick, le montrent plus
sombre.

## Espaces couleur

`--color-space` règle l'espace des positifs couleur : `srgb` (le défaut),
`adobe-rgb` ou `prophoto`, avec le profil ICC correspondant intégré. Les
espaces plus larges gardent les couleurs saturées que sRGB écrête, pour la
retouche : utilisez-les en TIFF 16 bits (ProPhoto dans un JPEG 8 bits
fait des aplats). La planche contact reste en sRGB ; le DNG a sa propre
couleur.

## Tailles réduites

- `--resize 3000` écrit le positif lui-même à 3000 pixels sur son grand
  côté, au lieu de la pleine taille du scan (jamais agrandi ; la résolution
  inscrite dans le fichier suit, pour que la taille d'impression reste).
- `--extra jpeg:2048` écrit aussi une copie réduite à côté de chaque
  positif, en `<positif>-2048.jpg` ; à répéter pour plusieurs tailles
  (`--extra jpeg:2048 --extra jpeg:800`). Cela marche aussi à côté d'un
  DNG.

Les deux sont réduits sur les valeurs linéaires (Lanczos) : le fin détail
clair garde sa luminosité.
