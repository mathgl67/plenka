# Tester votre appareil photo

plenka pilote certains appareils photo par USB : visée directe, mise au point, exposition,
déclenchement. Deux ont été essayés, un Nikon D750 et un Fujifilm X-T3. Son auteur n'a pas
les autres : votre appareil, branché dix minutes, dit si plenka peut le piloter, ou
ce qui manque. Vous ne photographiez rien de personnel, et aucun film n'est nécessaire.

Toutes les marques sont les bienvenues. Nikon et Fujifilm ont déjà un pilote ; les
Canon EOS, les Sony Alpha, les Olympus OM-D (OM System) et les Panasonic GH5 et G9 aussi, mais **personne
ne les a encore essayés** : c'est pour eux que votre aide compte le plus.

> [!NOTE]
> Cette page se sert de la ligne de commande. Linux est le plus simple : sous Windows et
> macOS, le système garde souvent l'appareil pour lui, et cela n'a pas été essayé.

## 1. Se préparer

1. Installez la [version nightly](https://github.com/mathgl67/plenka/releases/tag/nightly).
   Sous Linux, installez aussi [sa règle udev](install.md#donner-le-scanner-à-plenka) : une
   plus ancienne ne connaît pas tous les appareils.
2. Cherchez le réglage USB dans les menus de l'appareil :
   - **Fujifilm** : **prise de vue connectée USB auto** ;
   - **Sony** : **PC Remote** (« PC à distance » ou « Commande PC » selon le modèle), ou **MTP**
     s'il n'a pas ce choix ;
   - **Olympus**, **OM System** : sur l'écran de l'appareil, quand vous branchez le câble, la connexion
     qui laisse l'ordinateur le commander ; mettez-y une carte mémoire ;
   - **une autre marque** : **PTP**, ou **MTP/PTP** ; jamais **Stockage de masse**, ni **Lecteur de carte**.
3. Allumez l'appareil, branchez son câble, et quittez tout programme qui l'ouvre. Si le
   bureau le montre comme un disque, éjectez-le là.

## 2. Ce que l'appareil dit de lui-même

Rien n'est changé dans l'appareil, et aucune image n'est prise :

```sh
plenka dev camera --record camera-1.txt
```

**Vous devez voir** son nom, puis une liste. Un appareil sans pilote finit par « plenka
does not drive this camera by USB » (un Olympus dans un autre mode USB aussi, ou un GH5 dont le firmware
est antérieur au 2.3), ou un Sony qui n'est pas en PC Remote par « it takes no order from
the computer » : c'est attendu, et le fichier est ce qu'il nous faut.
Si aucun appareil n'est trouvé, essayez ses autres réglages USB.

## 3. Si plenka a un pilote pour lui

Mettez l'objectif en mise au point manuelle s'il a un commutateur (sur un Canon, laissez-le sur AF :
sans cela, la mise au point ne peut pas être déplacée), la molette sur **M**, et
visez n'importe quoi de bien éclairé. Puis, l'une après l'autre :

```sh
plenka dev camera --probe --record camera-2.txt
plenka dev camera --seen view.jpg --focus 300 --record camera-3.txt
plenka dev camera --shutter 1/60 --shoot 1 -o pictures --record camera-4.txt
```

Elles changent la vitesse et regardent la visée directe, déplacent un peu l'objectif, puis
prennent une image dans le dossier `pictures`. plenka remet les réglages à la fin, et n'efface
jamais rien sur la carte (les images d'un Olympus y restent). Vérifiez que l'image s'ouvre, et que les réglages de
l'appareil sont ceux d'avant.

Si une commande s'arrête sur une erreur, passez à la suivante : son fichier dit pourquoi.

## 4. Envoyer les fichiers

Ouvrez un ticket sur <https://github.com/mathgl67/plenka/issues/new/choose> avec le
modèle « A camera tested », et joignez les fichiers `camera-….txt`.

Ce sont des fichiers texte : lisez-les avant de les envoyer. Ils contiennent ce qui passe par le
câble, mais **pas** les images, le numéro de série, ni les textes gardés dans l'appareil, comme
votre nom ou votre copyright : seule leur longueur y est. Les noms des images prises et leur
date y sont.
