# Importer des images déjà scannées

Un labo vous a donné des JPEG, vous avez scanné le film avec un autre logiciel, ou vous
l'avez photographié avec un appareil numérique : plenka peut aussi trier, régler, signer et exporter ces images. Elles sont apportées
dans un rouleau, où chacune devient un scan. Les originaux sont seulement lus, jamais
modifiés.

Scanner le film avec plenka donne plus de matière : le JPEG d'un labo a perdu une
partie de ses ombres et de ses hautes lumières, et aucun réglage ne les ramène.

## Dans l'interface

1. **Importer des images…** se trouve sur l'écran de départ et dans le menu du
   rouleau, en haut à gauche. Vous pouvez aussi déposer des images, ou un dossier
   d'images, sur la fenêtre.
2. **Ajouter des images…** ou **Ajouter un dossier…**. Sous chaque nom est écrit ce
   que l'image va devenir, ou pourquoi elle ne peut pas être importée.
3. Dites ce qu'elles sont :
   - **Positifs** : des diapositives, ou des scans de négatifs faits par un labo. Ils
     sont montrés tels quels tant que vous ne changez pas de réglage.
   - **Négatifs couleur** ou **Négatifs noir et blanc** : des scans encore à
     inverser. plenka les inverse comme les siens.

   plenka propose un choix d'après ce qu'il voit. Il ne sait pas distinguer un
   négatif noir et blanc d'un positif, sauf dans le raw d'un appareil photo.
4. Choisissez le **Format du film** : la résolution sur le film en est calculée. Les
   fichiers la disent rarement (300 dpi est celle d'un tirage).
5. Choisissez où elles vont : dans le rouleau ouvert, après sa dernière vue, ou dans
   un nouveau. Des positifs et des négatifs ne vont pas dans le même rouleau.
6. **Importer**.

Une image déjà dans le rouleau n'est pas importée de nouveau.

### 16 bits sans profil

Certains TIFF 16 bits ne disent pas comment lire leurs valeurs, et plenka le
demande :

- **Scans bruts** : les fichiers bruts d'un logiciel de scan, comme ceux de VueScan.
  Ils paraissent très sombres à l'écran.
- **Images finies** : des fichiers qui s'affichent bien partout.

Le mauvais choix donne des images bien trop sombres ou trop pâles : importez-les
alors de nouveau, dans un autre dossier.

## Film photographié avec un appareil numérique

Importez les raws (NEF, CR2, CR3, ARW, RW2, ORF, PEF, DNG…), pas les JPEG de l'appareil :
il reste trop peu de valeurs dans un JPEG pour l'inverser. Dans un dossier, le JPEG écrit
à côté d'un raw est laissé de côté.

- **Le porte-film** autour du film est coupé.
- **Une seule résolution pour le rouleau**, puisque l'appareil ne bouge pas : mesurée sur
  les bords des vues quand du film clair se voit autour, sinon calculée d'après ce que le
  porte-film laisse voir et le format du film. `--resolution` impose la vôtre. Une image
  prise à une autre distance garde la sienne.
- **Exposez pour la base du film**, la partie la plus claire d'un négatif, le plus haut
  possible sans la saturer ; la lumière nue autour et dans les perforations peut saturer.
  plenka prévient quand c'est le film qui sature. En noir et blanc, ce que le vert a perdu
  est retrouvé par le rouge ou le bleu, tant que l'un d'eux tient ; en couleur, c'est
  perdu.
- **Les poses peuvent varier** dans un rouleau de négatifs : elles sont ramenées à la plus
  courte, d'après le temps, l'ouverture et les ISO des fichiers. Importez le rouleau en
  une fois : les vues ajoutées plus tard sont ramenées à l'exposition de celles déjà là,
  et une vue moins exposée peut y perdre ses parties les plus claires, ce que plenka
  signale (un dossier surveillé laisse deux diaphs pour cela). Gardez une seule ouverture et une seule mise au point.
- **L'émulsion vers l'objectif**, pour ne pas photographier à travers le support du
  film : voir [Quel côté du film](#quel-côté-du-film).
- **Les garder dans le rouleau, en DNG** (`--keep-raw`) met le raw à côté de son scan,
  sous le nom `NN-raw.dng` : les valeurs du capteur, inchangées, pour refaire le scan.
  Il suit la vue quand elle est renumérotée, protégée ou supprimée.

Pour voir les vues à mesure que vous les prenez, faites
[surveiller le dossier de l'appareil](scan-screen.md#avec-un-appareil-photo) par plenka.

Les négatifs couleur sont expérimentaux : ils n'ont pas encore été essayés sur de vrais.
Les diapositives prennent la balance des blancs et les couleurs de l'appareil. Il n'y a
pas d'infrarouge : enlevez la poussière avec [`--dust`](dust.md). Les capteurs qui ne
sont pas de Bayer (X-Trans de Fujifilm) ne sont pas encore lus : importez des TIFF
faits à partir d'eux.

### Quel côté du film

Sur un scanner comme sous un appareil photo, placez l'émulsion, le côté mat, vers
l'objectif ou le capteur : l'image n'est alors pas vue à travers le support transparent,
ses rayures et ses poussières.

- **Sur un scanner à plat**, l'émulsion va vers le bas, côté vitre. Les scans de plenka
  se lisent alors à l'endroit.
- **Sous un appareil photo**, elle va vers le haut, côté objectif. Les images se lisent
  alors à l'envers, comme dans un miroir : cochez
  [**Miroir**](crop.md#tourner-une-vue) (`--mirror`) pour le rouleau entier.

Si le porte-film de votre scanner ne tient le film à plat, ou net, que dans l'autre sens,
suivez sa notice : la planéité et la mise au point comptent davantage.

## À quoi s'attendre

- **Les couleurs** sont ramenées à sRGB : les plus vives d'une image en Adobe RGB ou
  en Display P3 sont perdues, et c'est écrit à côté de l'image. Un négatif garde ses
  propres canaux : seule la courbe de tons de son profil est retirée.
- **Les négatifs en 8 bits** (tous les JPEG) ont peu de valeurs à étirer : des
  réglages forts font apparaître des paliers dans un ciel. Préférez des TIFF 16 bits.
- **Les négatifs d'un rouleau** sont analysés ensemble. Des scans faits autrement, ou
  par un logiciel qui corrige chaque image à part, peuvent ne pas s'accorder :
  donnez-leur un rouleau à eux.
- **Infrarouge** : le quatrième canal d'un scan couleur 16 bits est pris pour lui, et
  sert à [enlever la poussière](dust.md). Un film noir et blanc n'en a pas qui serve.
- **Gris et couleur** : un rouleau est tout l'un ou tout l'autre. Des images grises
  importées avec des images en couleur passent en couleur.
- **Pas lus** : PNG, HEIC, les JPEG CMJN, les
  TIFF « big-endian », et une bande de plusieurs vues dans un seul fichier (elle
  n'est pas découpée).

Gardez les originaux hors du dossier du rouleau, ou dans un sous-dossier à eux.

## En ligne de commande

```sh
plenka import labo/*.jpg -o 2026-016/ --film slide --frame-size 135
plenka import vuescan/raw*.tif -o 2026-014/ --film color --frame-size 645 --profile linear
plenka import appareil/ -o 2026-015/ --film bw --frame-size 6x6 --keep-raw
```

Les images deviennent des `NN.tiff`, numérotés après ceux qui y sont, dans l'ordre de
leurs noms (2 avant 10).

- `--film slide|color|bw` : positifs, négatifs couleur, négatifs noir et blanc.
- `--frame-size 135` : le format du film ; ou `--resolution 2400`, si vous la
  connaissez.
- `--profile srgb|linear` : comment lire les valeurs, quoi que disent les fichiers.
  Par défaut, le profil de couleur est suivi ; sans profil, un JPEG ou 8 bits sont lus
  en sRGB, et pour 16 bits la commande demande de choisir.
- `--no-crop` : des négatifs déjà coupés à l'image ne sont ni recadrés ni redressés.
- `--no-ir` : laisse l'infrarouge de côté.
- `--keep-raw` : garde aussi les raws d'un appareil photo dans le rouleau, en
  `NN-raw.dng`.
- `--watch` : importe les images d'un dossier, puis chacune de celles qui y arrivent,
  jusqu'à <kbd>Ctrl</kbd>+<kbd>C</kbd>.
- `--again` : importe de nouveau les images que le rouleau a déjà.
- `--dry-run` : dit ce qui serait importé, et n'écrit rien.

Une image qui ne peut pas être importée est signalée, les autres le sont, et la
commande se termine en erreur.
