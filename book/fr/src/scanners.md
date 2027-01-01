# Scanners pris en charge

plenka est testé sur l'**Epson Perfection V850 Pro**, avec ses
porte-films.

| Scanner | ID USB | État |
|---|---|---|
| Perfection V850 Pro | `04b8:0151` | testé |
| Perfection V800 Photo | `04b8:0151` | le même scanner que le V850 pour le logiciel ; devrait fonctionner tel quel |
| Perfection V700 Photo / V750 Pro | `04b8:012c` | testé sur un V700 par un utilisateur : diapositives et négatifs couleur, infrarouge compris ; le V750 Pro a le même ID |
| Perfection V600 Photo | `04b8:013a` | expérimental : film dans le porte-film ; négatifs couleur avec infrarouge et N&B essayés sur un scanner ; voir [son micrologiciel](#le-perfection-v600) |
| Perfection 4990 Photo, 4870 Photo, GT-X970 | `04b8:012a`, `0128`, `0135` | non testés : les mêmes commandes que le V850 (FS, Digital ICE) ; le film sur la vitre seulement si le scanner annonce une seconde zone de film (c'est le cas du 4990) |
| Expression 1680 / 1680 Pro | `04b8:010e` | non testé ; plus ancien que le V850 : s'il n'a pas les commandes FS, `plenka info` le dit et donne son niveau ESC/I ; sans infrarouge |
| Perfection 1650 / 1650 Photo | `04b8:0110` | non testé, mais il parle les commandes du V850 : bandes et diapositives 35 mm (la zone de film fait 48 mm de large), sans infrarouge ; scannez à 1600 dpi, sa résolution propre |
| Perfection 1640SU, 1660, 2400, 2450, 3200 Photo, Expression 1600 | `04b8:010a`, `011e`, `011b`, `0112`, `011c`, `0107` | non testés ; on ne sait pas s'ils ont les commandes qu'il faut à plenka : sinon, plenka le dit et ne scanne rien ; sans infrarouge |
| Expression 10000XL, 11000XL, 12000XL | `04b8:0129`, `014b`, `015b` | non testés : les mêmes commandes que le V850 ; le film avec l'unité de transparence en option, sans infrarouge |
| Plustek OpticFilm 135 | `07b3:1422` | expérimental, jamais essayé par plenka sur un scanner : voir [les scanners OpticFilm](#les-scanners-opticfilm-de-plustek) ; sans infrarouge |
| Plustek OpticFilm 135i | `07b3:1436` | de même ; avec infrarouge |
| Plustek OpticFilm 8200i SE, 8200i Ai | `07b3:1825` | de même ; avec infrarouge, une vue à la fois |
| Plustek OpticFilm 8300i | `07b3:181f` | de même ; avec infrarouge, une vue à la fois |
| Canon CanoScan FS4000US | `04a9:3042` | expérimental : des négatifs numérisés en USB, en couleur avec leur infrarouge et en noir et blanc : voir [ses particularités](#le-canon-canoscan-fs4000us) |

D'autres modèles Epson sont connus du code (`plenka models`) mais non
testés. Si vous en avez un, un retour est le bienvenu : [Tester votre
scanner](testing.md) dit quoi faire, étape par étape. Un modèle que plenka ne connaît pas du tout peut être ajouté à
partir d'enregistrements d'un programme qui le pilote, celui du fabricant ou
VueScan : voir
[Faire prendre en charge votre scanner](new-scanner.md).

## Le Perfection V600

Le V600 oublie son micrologiciel quand on l'éteint : c'est le programme
qui numérise qui le lui envoie. Il appartient à Epson, plenka ne le
fournit donc pas. Donnez-le une fois :

```sh
plenka dev v600 --firmware v600-firmware.bin
```

plenka vérifie le fichier, le garde dans votre [dossier de
configuration](files.md#configuration) et l'envoie ensuite tout seul, depuis
l'interface aussi. Le seul moyen connu d'avoir ce fichier est de l'extraire
d'une capture USB de VueScan ou d'Epson Scan commencée scanner tout juste
allumé : `captures/usbseq.py --firmware`, dans les sources, le fait.

| Avec le V600 | |
|---|---|
| **Essayé sur un scanner** | les négatifs couleur avec infrarouge et le N&B, à 2400 et 3200 dpi, dans les porte-films 35 mm et 120, depuis l'interface aussi |
| **Vérifié sur des captures USB d'Epson Scan seulement** | les diapositives, 1600 et 6400 dpi |
| **Pas encore pris en charge** | les documents sur la vitre (numérisation en réflexion) |

Le scanner lit à 1600, 3200 ou 6400 dpi, et plenka réduit l'image à ce que vous
demandez :

- jusqu'à 1600 dpi, c'est le plus rapide ;
- au-dessus de 3200, c'est environ trois fois plus long qu'à 3200, pour peu de
  détail en plus ;
- l'infrarouge est toujours lu à 3200 dpi : avec lui, une résolution plus basse
  n'est pas plus rapide.

Retirez le fond blanc du couvercle.

> [!WARNING]
> plenka commande lui-même le moteur du V600, et c'est nouveau : restez à
> côté du scanner, et éteignez-le au moindre bruit inhabituel.

## Les scanners OpticFilm de Plustek

Les commandes de ces quatre scanners viennent
d'[OptiScan 135](https://github.com/sasha-nordiclab/optiscan135). plenka a
été vérifié avec ses enregistrements et avec un scanner simulé, pas encore
sur un vrai.

> [!WARNING]
> plenka commande lui-même le moteur de ces scanners. Restez près du
> scanner, et éteignez-le au moindre bruit inhabituel.

| | Résolutions lues | Infrarouge |
|---|---|---|
| OpticFilm 135 | 300, 3600 dpi | aucun : utilisez [`--dust`](dust.md) |
| OpticFilm 135i | 600, 1200, 3600, 7200 dpi | lu à 3600 dpi |
| OpticFilm 8200i | 600, 1200, 2400, 3600, 7200 dpi | lu à 600, 1200 ou 3600 dpi |
| OpticFilm 8300i | 1200, 3600 dpi | lu à 1200 ou 3600 dpi |

Toute autre résolution est lue à l'une de celles-ci, puis réduite.

**OpticFilm 135 et 135i.** plenka demande le porte-film quand il en a
besoin : présentez-le à la fente, ou poussez-le, comme le dit le message.
Le scanner l'entraîne et le garde. Tout le porte-film est numérisé en une
passe, et les vues y sont découpées : la première est longue, les suivantes
viennent aussitôt. La passe est gardée en mémoire, environ 1,1 Go à
3600 dpi, plus avec l'infrarouge. À 7200 dpi, le 135i met environ 9 minutes
et prend 4,6 Go de mémoire : sous Linux, plenka refuse si la place manque. À
la fin, **Éjecter le porte-film** dans l'écran de numérisation, ou `plenka
eject`, le rend.

**Nettoyage infrarouge** est grisé sur le 135, et à 7200 dpi sur les autres.

**OpticFilm 8200i et 8300i.** Poussez le porte-film à la main jusqu'à la vue voulue,
puis faites l'aperçu et numérisez cette vue ; déplacez le porte-film et
refaites l'aperçu pour la suivante.

Au-dessus de 600 dpi, le 8200i expose plus longtemps une vue dense, jusqu'à
près de 7 fois, pour moins de bruit dans ses parties sombres. plenka choisit
la durée d'après l'aperçu, et ramène la vue au même niveau que les autres ; la
numérisation dure d'autant plus longtemps.

Si plenka dit que le chariot d'un 8300i n'est pas à sa place, éteignez le
scanner, attendez 30 secondes et rallumez-le.

## Le Canon CanoScan FS4000US

plenka le commande en USB, pas en SCSI, avec le porte-film pour une bande de
six vues ou celui pour quatre diapositives montées : poussez-le avant l'aperçu,
le scanner l'entraîne. **Éjecter le porte-film** dans l'écran de numérisation, ou `plenka eject`, le rend.

> [!WARNING]
> Sur un vieux scanner, le porte-film peut glisser en revenant des dernières
> vues vers les premières : plenka dit que le scanner l'a perdu, ou les vues
> sont décalées. VueScan a le même souci. Débranchez le scanner, puis :
>
> - regardez les deux ressorts métalliques en haut du rail : ils appuient le
>   porte-film sur la roue dentée qui le déplace. S'ils sont détendus,
>   retendez-les doucement ;
> - retirez les fibres enroulées autour de cette roue.
>
> Poussez ensuite de nouveau le porte-film.

- L'aperçu n'est pas nécessaire : **Sans aperçu**, sur l'écran Numériser
  (`--pictures 1-6`), prend les six images à leurs places, entières ; décochez celles
  à ne pas numériser. Le porte-film ne fait alors qu'avancer : à préférer
  quand il a tendance à glisser.
  Après un aperçu, éjectez le porte-film et remettez-le avant de numériser : les
  vues trouvées sont gardées.
- Il lit à 500, 1000, 2000 et 4000 dpi ; toute autre résolution est lue à la
  suivante, puis réduite.
- Ne touchez pas au porte-film pendant la numérisation : s'il bouge entre une
  vue et son infrarouge, les poussières ne peuvent pas être nettoyées. plenka le
  dit alors, et la vue est à numériser de nouveau.
- Une vue panoramique (24 x 65 mm, celle d'un XPan) tient dans l'une des trois
  ouvertures du porte-film : sous les vues 1 et 2, 3 et 4 ou 5 et 6, jamais à cheval sur
  les barres entre elles. L'aperçu la trouve, avec au milieu un trait noir que la
  numérisation n'a pas ; avec le format **xpan**, l'aperçu lit aussi ce qui est sous
  ce trait, un peu plus longtemps. Si la vue n'est pas trouvée, ou sans aperçu,
  choisissez le format **xpan**, ou cochez **1+2**, **3+4** ou **5+6** (`--pictures 1+2`). Le
  scanner voit une vue à la fois : plenka la lit donc en deux ou trois morceaux qui se
  recouvrent, puis les assemble. Comptez deux à trois fois le temps d'une vue.
  Sans aperçu, toute l'ouverture est numérisée : recadrez à la main le bout vide.
- Sa lampe chauffe avant les vues, jusqu'à ce que sa lumière soit stable : deux à trois
  minutes à froid, et moins d'une après chaque passe infrarouge, qui la refroidit.
  Sans cette attente, un bout de la vue serait jusqu'à 10 % plus sombre.
- Son USB est lent : comptez une minute et demie pour l'aperçu, et à 2000 dpi
  quatre minutes par vue avec son infrarouge. À 4000 dpi, comptez neuf
  minutes et demie : le grain est plus fin, avec à peine plus de détails qu'à 2000.
- Arrêtez une numérisation avec le bouton de plenka ou Ctrl+C, une seule fois. Tué au
  milieu, plenka peut laisser le scanner muet : éteignez-le et rallumez-le.
- Quatre diapositives montées se numérisent dans le porte-diapositives : mettez leur
  grand côté dans le sens du porte-film, le scanner ne voit que 25 mm en travers.
  Choisissez le film **Diapositive** : **Sans aperçu** prend alors les quatre places
  (`--pictures 1-4`). Ce porte-film a été essayé vide, pas encore avec des diapositives.
