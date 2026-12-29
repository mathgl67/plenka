# Importer des images déjà scannées

Un labo vous a donné des JPEG, ou vous avez scanné le film avec un autre logiciel :
plenka peut aussi trier, régler, signer et exporter ces images. Elles sont apportées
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
   négatif noir et blanc d'un positif.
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
- **Pas lus** : les fichiers bruts d'appareil photo, PNG, HEIC, les JPEG CMJN, les
  TIFF « big-endian », et une bande de plusieurs vues dans un seul fichier (elle
  n'est pas découpée).

Gardez les originaux hors du dossier du rouleau, ou dans un sous-dossier à eux.

## En ligne de commande

```sh
plenka import labo/*.jpg -o 2026-016/ --film slide --frame-size 135
plenka import vuescan/raw*.tif -o 2026-014/ --film color --frame-size 645 --profile linear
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
- `--again` : importe de nouveau les images que le rouleau a déjà.
- `--dry-run` : dit ce qui serait importé, et n'écrit rien.

Une image qui ne peut pas être importée est signalée, les autres le sont, et la
commande se termine en erreur.
