# plenka

<img class="logo" src="images/logo.svg" alt="" width="128" height="128">

<p class="lead">La numérisation de film libre, rouleau par rouleau : numériser
un porte-film de négatifs, trouver les vues, les nettoyer à l'infrarouge,
et faire de tout un rouleau des positifs qui se ressemblent, comme des
tirages faits au même réglage d'agrandisseur.</p>

![Un négatif couleur, et son positif](images/negative-positive.webp)
*Kodak Portra 160NC : le scan tel qu'il arrive, et ce qu'en fait plenka.*

plenka parle lui-même au scanner, en USB : il n'a besoin ni de SANE ni du
pilote d'Epson. Il fonctionne sous Linux, macOS et Windows, et il est testé
sur l'Epson Perfection V850 Pro. Les [scanners pris en
charge](scanners.md) ont leur page.

Il se compose de deux programmes qui partagent tout :

- **`plenka-gui`**, l'interface : un écran de numérisation, la planche
  du rouleau, une vue de chaque image, et un export ;
- **`plenka`**, la ligne de commande : les mêmes numérisations et
  conversions, pour les scripts et les traitements par lots.

## Par où commencer

- Pour installer plenka et lui donner le scanner : [Installer](install.md).
- Pour numériser un premier rouleau, pas à pas : [Votre premier
  rouleau](quick-start.md), ou [en ligne de commande](first-roll-cli.md).
- Pour faire une chose précise (poussières, couleur, recadrage, export…) :
  les **Guides pratiques**, à partir de [Numériser un rouleau
  entier](scan-rolls.md).
- Pour savoir pourquoi un positif a cet aspect : [Du négatif au
  positif](conversion.md).
- Pour retrouver un bouton, une option ou un fichier : la **Référence**,
  comme [la fenêtre](interface.md), [`convert`](converting.md),
  [`plenka.toml`](settings-file.md).
- Un mot inconnu (densité, diaph, grade…) : [Les mots du guide](glossary.md).
- Pour vous sortir d'un ennui : [Dépannage](troubleshooting.md).

> [!NOTE]
> Les options de la ligne de commande et les clés des fichiers
> `plenka.toml` et `roll.toml` restent en anglais, comme dans le
> programme.

## Ce qu'il fait

- **Numérise** le film (en porte-film ou posé sur la vitre) et les documents
  sur le plateau, en 8 ou 16 bits, linéaire ou gamma 1,8, testé
  jusqu'à 3200 dpi.
- **Importe** des images déjà scannées, par un labo ou un autre logiciel, et du film
  [photographié avec un appareil numérique](importing.md#film-photographié-avec-un-appareil-numérique) ;
  certains sont pilotés en USB (Nikon, Fujifilm ; Canon, Sony, Olympus et Panasonic restent à essayer).
- **Trouve les vues** sur un aperçu à 100 dpi du porte-film et numérise
  chacune ; les vues qui se touchent sont séparées, les vues vides gardées
  pour que la numérotation suive le film.
- **Digital ICE** : une passe infrarouge, et un masque de défauts qui en
  est tiré pour retirer poussières et rayures sur le film couleur.
- **Convertit les négatifs** (N&B et couleur) en positifs : base du film et
  masque orange retirés, contraste par canal, exposition automatique avec
  une épaule douce dans les hautes lumières, ton local, clarté, netteté,
  réduction du grain et du bruit couleur, le tout à partir d'une seule
  analyse du rouleau entier.
- **Redresse et recadre** chaque vue sur son image, et la tourne dans le
  sens où l'appareil était tenu.
- **Retire les poussières du N&B**, qui n'a pas d'infrarouge (l'argent le
  bloque).
- **Écrit** des positifs TIFF, JPEG ou DNG linéaire avec un profil ICC
  (sRGB, Adobe RGB, ProPhoto) et les informations du rouleau en XMP, plus
  une **planche contact** A4 en PDF.

Les scans bruts sont gardés : toute conversion peut être refaite plus tard,
avec d'autres réglages, sans numériser à nouveau.
