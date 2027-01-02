# L'écran Numériser

**Numériser** numérise le film dans le porte-film, comme
[`plenka scan-frames`](scanning.md), dans le rouleau ouvert, dont la
planche montre les vues au fil de la numérisation.

![L'écran Numériser après un aperçu](images/scan.webp)
*L'aperçu du porte-film avec les vues trouvées, et les réglages de la numérisation.*

Le panneau suit le travail en cinq étapes, celle à faire maintenant marquée :
le rouleau, le film, l'aperçu, les vues à vérifier, la numérisation.

En haut, **Scanner** ou **Appareil** : avec un appareil photo, le panneau est
[un autre](#avec-un-appareil-photo).

Avec plusieurs scanners branchés, **Scanner**, en haut, en choisit un, gardé pour les
fois suivantes ; deux du même modèle sont montrés avec leur port USB. **Actualiser** les
cherche de nouveau. Les vues sont toujours numérisées sur le scanner de l'aperçu : après
en avoir choisi un autre, refaites l'aperçu. Si celui choisi n'est pas branché, l'aperçu
utilise le premier trouvé, et le panneau le dit.

## 1. Rouleau

Tant qu'aucun rouleau n'est ouvert, les autres étapes attendent. Au milieu de la
fenêtre :

- **Nouveau rouleau…** demande un nom et le dossier où le mettre, gardé pour le
  suivant. Le dossier du rouleau lui-même est créé par le premier aperçu.
- **Ouvrir un dossier de scans…** en ouvre un qui existe.
- **Récents** liste les rouleaux déjà ouverts, avec leurs vues, leur film et
  leur date.

Un dossier déposé sur la fenêtre s'ouvre aussi, et des images déposées sont
[importées](importing.md) ; le menu du rouleau, en haut à gauche, en ouvre un de
même. Une fois un rouleau ouvert, cette étape montre le nom des scans et
la vue par laquelle ce lot commence.

## 2. Film

| | |
|---|---|
| **Film** | Négatif couleur, Négatif N&B ou Diapositive |
| **Film sur** | **Porte-film**, ou **Vitre** pour les 8x10 et autres plan-films posés sur la vitre (mise au point sur la vitre, sans nettoyage infrarouge) |
| **Format** | le format de vue du film (`135`, `half`, `645`, `6x7`, `4x5`…) ou `auto` : voir [format de vue](scan-rolls.md#vues-qui-se-touchent-vues-vides) |

Seul ce que le scanner sait faire est proposé : sans vitre pour les films (V600,
OpticFilm, FS4000US), **Film sur** n'est pas affiché, ni **Passes** plus bas,
et **Résolution** donne celles du scanner (OpticFilm, FS4000US).

## 3. Aperçu

| | |
|---|---|
| **Aperçu à** | la résolution de l'aperçu : plus fine pour placer les vues à la main, plus lente |
| **Détection** | la marge gardée autour de chaque vue, et la vue la plus courte |

**Aperçu** numérise le porte-film et dessine les vues trouvées, numérotées.
Pendant ce temps, il dit ce que fait le scanner, et depuis combien de temps.

Un autre film, une autre place ou un autre format choisi ensuite : l'aperçu est
assombri, **Périmé**, et il est à refaire.

**Sans aperçu** (FS4000US seulement) s'en passe : les images du porte-film sont toujours
aux mêmes places, à cocher à l'étape suivante, comme les
[panoramiques](scanners.md#le-canon-canoscan-fs4000us), sur deux d'entre elles.

**Tourner l'aperçu** (<kbd>R</kbd>, <kbd>Maj</kbd>+<kbd>R</kbd>) le montre tourné par
quarts de tour, pour voir les images à l'endroit. À l'écran seulement : les vues
sont numérisées, numérotées et enregistrées comme avant. Les aperçus suivants
sont montrés tournés de même.

## 4. Vues

Vérifiez les vues trouvées. Une vue avec un **?** près de son numéro est à
regarder d'abord, le panneau dit pourquoi : plus petite que les autres (coupée au
bord ?), aucune image vue là, ou séparée d'une suite plus longue.

**Modifier les vues** déplie comment les changer :

- Faites glisser une vue pour la déplacer, ses bords pour la
  redimensionner.
- Glissez sur le porte-film pour dessiner une vue que la détection a
  manquée.
- <kbd>Suppr</kbd> retire la vue sélectionnée ; les flèches la déplacent de
  0,1 mm (1 mm avec <kbd>Maj</kbd>).
- Molette (ou <kbd>+</kbd> <kbd>-</kbd>) pour zoomer ; glissez avec
  <kbd>Espace</kbd> enfoncée, ou avec le bouton droit ou du milieu, pour
  déplacer la vue.

## 5. Numériser

| | |
|---|---|
| **Résolution** | des vues ; 2400 dpi par défaut. Choisissez-la dans la liste, ou **Personnalisé…** pour en taper une autre |
| **Passes** | chaque ligne lue plusieurs fois et moyennée : moins de bruit dans les zones denses, autant de fois plus lent |
| **Nettoyage infrarouge** | Digital ICE (film couleur et diapositives dans le porte-film ; désactivé pour les autres) |

Dessous, ce qu'ils donnent : la taille des vues en pixels et sur le disque, et,
une fois des vues numérisées ainsi sur ce scanner, la durée approximative du lot.

**Numériser N vues** les numérise dans le dossier du rouleau, numérotées à la suite
des scans déjà là : un second chargement de bandes est simplement le lot
suivant. Le niveau du noir du porte-film et le format vont dans
`plenka.toml`.

Le rouleau s'ouvre sur la planche avec la première vue, et chaque
vue suivante y apparaît dès qu'elle est numérisée, son aperçu converti
pendant que la numérisation continue. **Numériser**, dans la colonne de gauche,
montre l'avancement à toute étape, et son panneau a **Arrêter le scan**. Après un arrêt, les vues numérisées restent,
et **Numériser** reprend avec le reste.

Tant qu'elles ne sont pas numérisées, les autres vues du lot comptent dans
l'analyse du rouleau telles que l'aperçu du porte-film les montre : la première vue
est tout de suite proche de ce qu'elle sera avec tout le chargement, et plus souvent dans le
bon sens. Les bandes suivantes
peuvent encore déplacer le rouleau ; une vue que vous avez réglée
[reste comme vous l'avez réglée](scan-rolls.md#une-vue-réglée-pendant-que-le-rouleau-grandit).

Pendant que le scanner travaille, l'ordinateur ne se met pas en veille de
lui-même (l'écran peut s'éteindre, et fermer un portable le met toujours en
veille). Un lot qui ne tiendrait pas sur le disque est refusé avant de
commencer.

Le lot suivant ne demande que le clavier : <kbd>Ctrl</kbd>+<kbd>P</kbd>
montre cet écran depuis le rouleau, pressé à nouveau il fait l'aperçu du
porte-film ; <kbd>Ctrl</kbd>+<kbd>Entrée</kbd>
numérise les vues trouvées.

Un lot en cours continue dans son rouleau si un autre est ouvert entre-temps ;
le lot suivant va dans le rouleau ouvert.

L'écran se souvient de ses réglages et de la taille de la fenêtre pour la
prochaine fois.

## Avec un appareil photo

**Appareil** sert au film photographié avec un appareil numérique : chaque image rejoint le
rouleau quand vous la prenez, inversée et montrée sur la planche. Une vue floue ou mal
placée se voit donc pendant que le film est encore là. Comment exposer, et quel côté du film
photographier : voir
[Film photographié avec un appareil numérique](importing.md#film-photographié-avec-un-appareil-numérique).

### Par USB : un appareil piloté par plenka

Allumez l'appareil et branchez son câble USB. Choisissez le film et son **format**, puis **Connecter l'appareil**. Aucune carte mémoire n'est nécessaire : les
images passent par la mémoire de l'appareil, et une carte présente n'est ni écrite ni effacée. Un Olympus fait exception, voir plus bas.

Un **Fujifilm** demande deux choses de plus : dans son menu, le mode de connexion **prise de
vue connectée USB automatique**, et l'extinction automatique désactivée. Il garde dans sa
mémoire interne chaque image envoyée : plenka y supprime celles qu'il a prises lui-même, une
fois écrites sur l'ordinateur et relues, jamais une autre, jamais sur la carte.

Un **Sony** doit être sur **PC Remote** dans son menu (connexion USB ; « PC à distance » ou « Commande PC »
selon le modèle). plenka pilote les **Alpha** qui ont ce choix et, chez **Canon**, les **EOS** sauf les EOS M : aucun n'a encore été essayé,
voir la fin de cette partie. Sur les plus anciens Canon (40D, 450D, 1000D), mettez le
commutateur de l'objectif sur MF. Sur les autres Canon, laissez-le sur AF, sinon plenka ne peut pas
déplacer la mise au point : il ne refait pas le point au déclenchement.

Un **Olympus** ou **OM System** (les OM-D E-M1 et E-M5 Mark II, l'OM-1) **a besoin d'une carte
mémoire** : ses images, celles qui testent l'exposition aussi, y vont et y restent, plenka ne fait que les
copier. Quand vous branchez le câble, choisissez sur son écran la connexion qui laisse l'ordinateur le
commander. Chez **Panasonic**, plenka pilote le **GH5** (avec son firmware 2.3 ou plus récent) et le
**G9** ; réglez leurs fichiers sur **RAW** et leur mise au point sur **MF** dans l'appareil. Mettez la
molette de mode de ces deux marques sur **M** : plenka ne peut pas la changer. Aucune des deux n'a encore
été essayée.

plenka met l'appareil sur **M** et désactive son ISO automatique pour la session, et le dit ; s'il
ne le peut pas, il vous avertit. Sur un Fujifilm, mettez la bague de diaphragme de l'objectif
sur **A**, pour que plenka règle l'ouverture.

Ce qui se fait une fois pour le rouleau est en deux parties, qui se replient quand c'est bon ;
un clic sur leur titre les rouvre.

1. **Mise au point** fait passer l'objectif des deux côtés de l'endroit le plus net, sur le
   grain au milieu de l'image, et l'y laisse : **Net** s'affiche alors, au bout d'une vingtaine
   de secondes. Ne touchez pas au banc de reproduction pendant ce temps. La première fois, un
   Nikon ou un Canon commence par faire le point lui-même. Quand rien n'est net à proximité, il
   le refait ; avec un Fujifilm, plenka parcourt toute la course de l'objectif, une dizaine de
   secondes de plus ; avec un Sony, un Olympus ou un Panasonic, approchez-vous du point à la main.
   **À la main** a des flèches qui déplacent
   l'objectif, plus près ou plus loin, et la barre de **netteté**, au plus haut là où c'est le
   plus net ; un clic dessus recommence.

   **Vérifier le parallélisme**, une fois le film net, sert à régler le banc : un film qui n'est
   pas parallèle au capteur a un côté flou, quelle que soit la mise au point. Placez une vue
   détaillée jusqu'aux bords, puis attendez une quarantaine de secondes. plenka cherche où
   l'objectif doit être pour que chaque côté soit le plus net, et dit lequel est plus loin de
   l'appareil, de combien de fois l'écart admis. Bougez le film ou l'appareil, et vérifiez de
   nouveau, jusqu'à ce que les deux sens soient **parallèles**. Fermez le diaphragme à
   l'ouverture que vous utiliserez : elle en admet plus. L'objectif doit avoir un moteur de
   mise au point. **Arrêter** abandonne la recherche ou la vérification.
2. **Exposition** : choisissez l'ouverture et l'ISO, placez sous l'objectif un morceau du film
   avec son bord clair, puis **Régler l'exposition**. plenka cherche la vitesse à l'aide de quelques images,
   5 au plus, qui ne rejoignent pas le rouleau. Si aucune vitesse ne convient, il dit
   s'il faut changer l'ouverture, l'ISO ou l'éclairage. Gardez ensuite les mêmes réglages pour
   tout le rouleau : plenka ne les change pas de lui-même.

Pour régler l'exposition à la main :

- **Ouverture**, **Vitesse**, **ISO** ont les valeurs de l'objectif et de l'appareil. **+** donne
  toujours plus de lumière et **-** moins, par tiers de stop ou par stop (**Pas**).
- **Tester sans rien changer** prend une image, mesure ses valeurs raw et la jette. plenka dit
  de combien le film n'est pas bien exposé, et propose une vitesse. Les parties les plus
  claires du film, à droite du graphique, doivent finir dans la bande colorée ; le graphique
  bouge avec les réglages. Si elles étaient perdues, testez à nouveau après le changement.

Au-dessus de la visée directe, **3x**, **6x** et **1:1** grossissent son milieu, un clic dessus
aussi, et **En positif** inverse le film, pour le cadrer. La visée ne dit pas si le film est
bien exposé : seule une image le dit.

Puis, pour chaque vue, **Déclencher la vue …** (<kbd>Ctrl</kbd>+<kbd>Entrée</kbd>), ou le bouton
de l'appareil : la vue rejoint le rouleau pendant que la visée continue. Elle est prise sans
refaire le point. La dernière est montrée au-dessus du bouton, avec son exposition, mesurée
à chaque fois.

**Déconnecter** rend ses réglages à l'appareil.

Si plenka dit que l'appareil est utilisé, un autre programme le tient : `gphoto2`, ou le gestionnaire de
fichiers du bureau ; éjectez-le là.

> [!NOTE]
> Essayé sur un Nikon D750 et un Fujifilm X-T3 seulement, sous Linux, et pas encore avec un
> film. Les autres Fujifilm à prise de vue connectée (X-T2, X-T4, X-T5, X-H1, X-H2, X-Pro2,
> X-Pro3, GFX) se pilotent par les mêmes commandes, mais n'ont pas été essayés. Les **Canon EOS**,
> **Sony Alpha**, **Olympus** et **Panasonic** sont expérimentaux : personne ne les a essayés avec plenka. Avec l'un d'eux, ou
> une autre marque, voir [Tester votre appareil photo](new-camera.md).

### Par son dossier : n'importe quel appareil

plenka ne pilote pas l'appareil : son logiciel (celui du fabricant, ou `gphoto2`) enregistre
les images dans un dossier, que plenka surveille.

> [!NOTE]
> Essayé avec un Nikon D750 et `gphoto2`, pas encore avec un film. Si vous vous en servez
> avec un autre appareil, [dites-nous](https://github.com/mathgl67/plenka/issues)
> comment cela s'est passé, avec l'appareil et le logiciel.

1. **Rouleau** : comme plus haut.
2. **Film** : le film et son **format**, d'où la résolution est calculée.
3. **Images** : le dossier où le logiciel de l'appareil enregistre, pas celui du rouleau.
   Les images déjà là sont laissées, sauf si vous cochez **Aussi les … images déjà là**.
   **Les garder dans le rouleau, en DNG** garde les raws à côté des scans.
4. **Surveiller le dossier**. La planche s'ouvre à la première image. **Numériser**, dans la
   colonne de gauche, dit combien sont arrivées, et son panneau a **Arrêter la
   surveillance**.

Avec `gphoto2`, dans le dossier surveillé :

```sh
gphoto2 --set-config recordingmedia=1 --capture-tethered --filename '%Y%m%d-%H%M%S-%f.%C'
```

`recordingmedia=1` sert à un Nikon sans carte mémoire, qui sinon ne déclenche pas : les
images passent par sa mémoire interne. Les noms donnés gardent chaque image à part.

Une vue dont le film sature l'appareil est signalée aussitôt : exposez moins et refaites-la.
Un JPEG enregistré à côté d'un raw est laissé de côté. Ouvrir un autre rouleau met fin à la
surveillance.

> [!TIP]
> Les porte-films d'Epson ramassent la poussière. Avec le nettoyage
> infrarouge, une vue avec trop de défauts est marquée comme
> poussiéreuse : soufflez la bande, puis numérisez cette vue à nouveau.
