# plenka

<img class="logo" src="images/logo.svg" alt="" width="128" height="128">

<p class="lead">La numérisation de film libre, rouleau par rouleau : numériser
un porte-film de négatifs, trouver les vues, les nettoyer à l'infrarouge,
et faire de tout un rouleau des positifs qui se ressemblent, comme des
tirages faits au même réglage d'agrandisseur.</p>

plenka parle lui-même au scanner, en USB : il n'a besoin ni de SANE ni du
pilote d'Epson. Il fonctionne sous Linux, macOS et Windows, en deux
programmes qui partagent tout :

- **`plenka-gui`**, l'interface : un écran de numérisation, une table
  lumineuse du rouleau, une vue de chaque image avec comparaison
  avant/après, et un export ;
- **`plenka`**, la ligne de commande : les mêmes numérisations et
  conversions, pour les scripts et les traitements par lots.

## Scanners

plenka est testé sur l'**Epson Perfection V850 Pro**, avec ses
porte-films.

| Scanner | ID USB | État |
|---|---|---|
| Perfection V850 Pro | `04b8:0151` | testé |
| Perfection V800 Photo | `04b8:0151` | le même scanner que le V850 pour le logiciel ; devrait fonctionner tel quel |
| Perfection V700 Photo / V750 Pro | `04b8:012c` | testé sur un V700 par un utilisateur : diapositives et négatifs couleur, infrarouge compris ; le V750 Pro a le même ID |
| Perfection V600 Photo | `04b8:013a` | expérimental : film dans le porte-film ; négatifs couleur avec infrarouge et N&B essayés sur un scanner ; voir [son micrologiciel](install.md#le-micrologiciel-du-perfection-v600) |
| Perfection 4990 Photo, 4870 Photo, GT-X970 | `04b8:012a`, `0128`, `0135` | non testés : les mêmes commandes que le V850 (FS, Digital ICE) ; le film sur la vitre seulement si le scanner annonce une seconde zone de film (c'est le cas du 4990) |
| Expression 1680 / 1680 Pro | `04b8:010e` | non testé ; plus ancien que le V850 : s'il n'a pas les commandes FS, `plenka info` le dit et donne son niveau ESC/I ; sans infrarouge |
| Expression 10000XL, 11000XL, 12000XL | `04b8:0129`, `014b`, `015b` | non testés : les mêmes commandes que le V850 ; le film avec l'unité de transparence en option, sans infrarouge |

D'autres modèles Epson sont connus du code (`plenka models`) mais non
testés. Si vous en avez un, un retour est le bienvenu : la
sortie de `plenka info` et de `plenka scan-frames --dry-run` est un bon
début. Un modèle que plenka ne connaît pas du tout peut être ajouté à
partir d'enregistrements du programme d'Epson : voir
[Faire prendre en charge votre scanner](new-scanner.md).

## Ce qu'il fait

- **Numérise** l'unité de transparence (porte-films ou film posé sur la
  vitre) et le plateau, en 8 ou 16 bits, linéaire ou gamma 1,8, testé
  jusqu'à 3200 dpi.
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

## Organisation de ce guide

- [Premiers pas](install.md) : installer, donner à plenka l'accès au
  scanner, numériser et convertir un premier rouleau.
- [L'interface](interface.md) : tout ce que fait `plenka-gui`, écran par
  écran.
- [La ligne de commande](scanning.md) : `scan-frames`, `convert` et les
  autres commandes, avec chaque option.
- [Référence](settings-file.md) : les fichiers que plenka lit et écrit à
  côté d'un rouleau, et que faire quand le scanner ne répond pas.

> [!NOTE]
> Les options de la ligne de commande et les clés des fichiers
> `plenka.toml` et `roll.toml` restent en anglais, comme dans le
> programme.
