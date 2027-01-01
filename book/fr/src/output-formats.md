# Formats de sortie

| Format | |
|---|---|
| **TIFF** | 8 ou 16 bits (`--output-depth`), avec un profil ICC : sRGB, Adobe RGB ou ProPhoto en couleur, gris en N&B ; compressé sans perte (voir [Compression](#compression)) |
| **JPEG** | 8 bits, avec les mêmes profils ICC ; qualité `--jpeg-quality` (92) |
| **DNG** | DNG linéaire du positif *avant* la courbe de tons, pour les logiciels de développement raw ; compressé sans perte |

Une [recette](exporting.md#recettes) d'export les règle pour ses positifs ;
les options ci-dessous sont celles de `plenka convert -o`. Chaque positif
porte les informations du rouleau en XMP : voir [roll.toml](roll-information.md#dans-les-positifs).

## DNG

Le DNG (LinearRaw, 16 bits) contient le positif avec la base du film, la
balance, le nettoyage infrarouge, la rotation et le miroir appliqués, mais
sans épaule, sans netteté et sans courbe de sortie, sans vos
[retouches](retouch.md), et avec les points que `--dust` enlève ailleurs : c'est un fichier raw, à retoucher ensuite.
L'exposition automatique est enregistrée comme BaselineExposure, avec un
diaph de marge au-dessus du point blanc : Lightroom, darktable ou
RawTherapee l'ouvrent comme un fichier raw, avec toute la latitude. Les
outils qui ignorent BaselineExposure, comme ImageMagick, le montrent plus
sombre.

Il contient aussi un aperçu, un JPEG de 2048 pixels, que les gestionnaires de
fichiers montrent sans développer le fichier : l'image avec son exposition, mais
sans les réglages que le DNG laisse de côté.

## Compression

Les fichiers TIFF et DNG sont compressés sans perte par défaut : les
pixels relus sont exactement ceux écrits. `--compression none` les écrit sans
compression, un peu plus vite ; une [recette](exporting.md#recettes) offre le
même choix.

Le gain dépend du grain :

| Fichier | Taille, par rapport au fichier non compressé |
|---|---|
| scan couleur 16 bits | environ 70 % |
| scan N&B 16 bits, granuleux | environ 85 % |
| passe infrarouge 8 bits | environ 40 % |
| positif 16 bits | environ 80 % |
| DNG | environ 60 % |

- **TIFF** : Deflate avec le prédicteur horizontal, que connaissent tous les
  logiciels qui lisent le TIFF, sous le nom « ZIP ». Les scans bruts de
  `scan-frames` et `scan` sont compressés de la même façon.
- **DNG** : le JPEG sans perte, la compression habituelle des DNG.
- **Au-delà de 4 Gio** : un TIFF est écrit en BigTIFF, que certains logiciels
  ne lisent pas ; un DNG s'arrête là.
- **En lecture**, plenka prend les TIFF non compressés, Deflate et LZW.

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
