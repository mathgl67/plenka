# Faire prendre en charge votre scanner

plenka parle à un scanner comme le fait le programme de son fabricant. Pour
un modèle qu'il ne connaît pas encore, c'est un enregistrement de ce qu'un
programme qui marche dit au scanner pendant qu'il numérise qui permet à
plenka de l'apprendre. Le Perfection V600 d'Epson, un scanner à plat, et le
FS4000US de Canon, un scanner de film, ont été ajoutés ainsi.

Si votre scanner est déjà dans la liste de [Tester votre
scanner](testing.md), suivez plutôt cette page-là : elle est plus courte.

Cette page explique comment faire ces enregistrements et les envoyer.
Aucune connaissance en programmation n'est nécessaire : vous installez un
programme gratuit, Wireshark, qui enregistre ce qui passe par le câble
USB, et vous numérisez comme d'habitude. Comptez environ une heure. Les
enregistrements ne changent rien sur votre ordinateur ni sur votre
scanner.

**De quelle sorte est le vôtre ?** Les enregistrements à faire ne sont pas
les mêmes :

- un **scanner à plat** a une vitre : le film y est posé dans un porte-film,
  et vous tracez le cadre voulu n'importe où sur l'aperçu ;
- un **scanner de film** n'a pas de vitre : il avale une bande ou des
  diapositives, souvent dans un porte-film qu'il déplace lui-même, et
  numérise une vue à la fois.

## 1. D'abord, ouvrir un ticket

Certains modèles n'ont besoin que d'une ligne ajoutée à plenka, sans
enregistrement. Avant d'y passer une heure, demandez :

1. Trouvez l'identifiant USB de votre scanner. Ce sont deux groupes de
   quatre caractères, le premier étant celui du fabricant : `04b8` pour
   Epson, `04a9` pour Canon, `07b3` pour Plustek :
   - avec plenka : lancez `plenka list`, qui affiche par exemple
     `04b8:013a@2  bus 3 addr 8  unknown (EPSON Scanner)` ;
   - sous Linux sans plenka : `lsusb`, la ligne au nom du fabricant
     (« Seiko Epson » pour Epson) ;
   - sous Windows sans plenka : Gestionnaire de périphériques, le scanner
     (sous « Périphériques d'images »), Propriétés → Détails → ID du
     matériel : `VID_04B8&PID_013A` donne `04b8:013a`.
2. Ouvrez un ticket sur <https://github.com/mathgl67/plenka/issues/new/choose>
   avec le modèle « A new scanner » : votre modèle, son identifiant, s'il
   est à plat ou de film, le système de votre ordinateur.

plenka ne pilote les scanners que par USB : si le vôtre a aussi une prise SCSI
ou FireWire, utilisez la prise USB, pour les enregistrements aussi.

La réponse dira si des enregistrements sont nécessaires. Si oui,
continuez.

## 2. Avant d'enregistrer

- **Un programme qui marche avec votre scanner** sur cet ordinateur ; la suite
  de la page l'appelle « le programme de numérisation ».
  - Epson : Epson Scan ou Epson Scan 2 sous Windows ; Epson Scan 2 sous
    Linux (à télécharger sur le site d'assistance d'Epson pour votre modèle,
    avec son « non-free plugin » si le site en propose un). Des
    enregistrements de VueScan aident aussi, comme seconde source.
  - Un autre fabricant : son propre programme, s'il tourne encore. Ceux des
    scanners de film anciens ne tournent souvent plus sur un système récent :
    VueScan seul suffit, comme pour le FS4000US.
- **Sous Windows, si vous avez installé WinUSB pour plenka avec Zadig**,
  le programme de numérisation ne voit plus le scanner. Rendez-lui son pilote :
  Gestionnaire de périphériques, le scanner, Désinstaller l'appareil,
  cochez « Supprimer le pilote », puis débranchez le scanner et
  rebranchez-le.
- **Une bande de négatifs couleur** dans le porte-film 35 mm, celui que
  vous utilisez. Six vues, c'est le mieux : le haut et le bas du
  porte-film servent. Choisissez des vues faciles à distinguer.
- **Un scanner de film en bon état.** Numérisez une fois toute la bande sans
  enregistrer, et regardez les images : un porte-film qui glisse ou qui
  accroche donne des enregistrements trompeurs. Si c'est le cas, dites-le
  d'abord dans le ticket.
- **Fermez les autres programmes de numérisation.** Un seul programme à
  la fois peut utiliser le scanner.
- **Un dossier** pour les enregistrements, par exemple
  `captures-scanner` sur votre bureau.

## 3. Enregistrer sous Windows

**À installer une fois.**

1. Téléchargez Wireshark sur <https://www.wireshark.org/download.html>
   (Windows x64 Installer) et lancez-le.
2. Dans l'installateur, laissez Npcap tel quel sur la page « Packet
   Capture » ; sur la page **USB Capture**, cochez **Install USBPcap**.
3. Redémarrez l'ordinateur quand l'installateur le demande.

**Pour chaque enregistrement.**

1. Ouvrez Wireshark. Son premier écran liste des interfaces : celles
   nommées `USBPcap1`, `USBPcap2`… sont les ports USB de l'ordinateur,
   par groupes.
2. Cliquez sur la petite roue dentée à gauche de `USBPcap1`. Une fenêtre
   liste les appareils de ce groupe. Si votre scanner n'y est pas,
   fermez-la et essayez `USBPcap2`, et ainsi de suite.
3. Dans la fenêtre du groupe qui a le scanner :
   - décochez **Capture from all devices connected** et cochez le scanner
     seul, pour que rien d'autre ne soit enregistré (votre clavier, par
     exemple) ;
   - cochez **Capture from newly connected devices** : certains scanners
     redémarrent pendant que le programme les prépare ;
   - mettez **Snapshot length** et **Capture buffer length** à la plus
     grande valeur proposée (au moins 1048576) ;
   - cliquez sur **Start**. Wireshark affiche maintenant une ligne par
     message.
4. Faites avec le programme de numérisation ce que demande la liste de la
   section 6.
5. Attendez une dizaine de secondes après que le scanner a fini de bouger
   et s'est tu, puis cliquez sur le carré rouge (arrêt) de
   Wireshark.
6. **Fichier → Enregistrer sous** (File → Save As), dans votre dossier,
   type « pcapng », au nom de la ligne de la liste :
   `a1-cold-start.pcapng`.

USBPcap n'a pas encore été essayé avec les outils de plenka : faites le
premier enregistrement (A1 ou F1), envoyez-le seul et attendez la réponse
avant les autres.

## 4. Enregistrer sous Linux, avec la fenêtre de Wireshark

**À installer une fois.** Dans un terminal, copiez ces lignes :

```sh
# Fedora
sudo dnf install wireshark
sudo usermod -aG wireshark,usbmon $USER

# Debian, Ubuntu (répondez « Oui » quand il demande si les utilisateurs
# non privilégiés peuvent capturer)
sudo apt install wireshark tshark
sudo usermod -aG wireshark $USER
```

Fermez la session et rouvrez-la, pour que la dernière ligne compte.

**À chaque démarrage de l'ordinateur**, avant d'enregistrer :

```sh
sudo modprobe usbmon
# Debian, Ubuntu seulement :
sudo setfacl -m u:$USER:r /dev/usbmon*
```

**Pour chaque enregistrement.**

1. Branchez le scanner et allumez-le, puis lancez `lsusb` dans un
   terminal. Sa ligne se lit par exemple `Bus 003 Device 008: ID
   04b8:013a Seiko Epson Corp.` : notez le bus (`3`) et l'appareil
   (`8`).
2. Ouvrez Wireshark et double-cliquez sur **usbmon3** (le numéro du
   bus). Il enregistre tout ce qui passe sur ce bus.
3. Faites avec le programme de numérisation ce que demande la liste de la
   section 6.
4. Attendez une dizaine de secondes après que le scanner a fini de bouger
   et s'est tu, puis cliquez sur le carré rouge (arrêt).
5. **Ne garder que le scanner.** Relancez `lsusb` : le numéro de
   l'appareil change quand le scanner est branché ou redémarre. Dans la
   barre de filtre en haut de Wireshark, tapez `usb.device_address == 8`
   (votre numéro) et appuyez sur Entrée. Si le numéro a changé pendant
   l'enregistrement, gardez les deux :
   `usb.device_address == 7 || usb.device_address == 8`. Un doute sur
   lequel c'est ? **Statistiques → Conversations** (Statistics →
   Conversations), onglet USB : le scanner est l'appareil qui a de loin
   le plus d'octets.
6. **Fichier → Exporter les paquets spécifiés** (File → Export Specified
   Packets), choisissez **Tous les paquets** et **Affichés** (All
   packets, Displayed), type « pcapng », au nom de la ligne de la liste :
   `a1-cold-start.pcapng`. N'envoyez pas l'enregistrement non filtré : il
   contient tout ce qui passe sur le bus, y compris les touches d'un
   clavier.

## 5. Enregistrer sous Linux, en ligne de commande

La même chose sans la fenêtre de Wireshark : installez et préparez comme
à la section 4, puis pour chaque enregistrement, dans un terminal, avec
le bus et l'appareil que donne `lsusb` :

```sh
dumpcap -i usbmon3 -B 64 -w all.pcapng
```

Faites ce que demande la liste, attendez 10 secondes une fois le scanner
silencieux, et arrêtez avec <kbd>Ctrl</kbd>+<kbd>C</kbd>. Gardez ensuite
les seuls messages du scanner, au nom de la ligne de la liste, et
effacez l'enregistrement complet :

```sh
tshark -r all.pcapng -Y 'usb.device_address == 8' -w a1-cold-start.pcapng
rm all.pcapng
```

Sous Linux, un transfert est gardé jusqu'à 245 760 octets, quelles que
soient les options : c'est la limite du système. Cela a suffi pour le
V600 ; USBPcap, sous Windows, les garde entiers.

## 6. Quoi enregistrer

Un fichier par ligne de la liste de votre sorte de scanner. Avant chacun,
lancez l'enregistrement ; après, arrêtez et enregistrez.

Pour chaque fichier, notez dans un fichier texte `notes.txt` : le
programme et sa version, la résolution, quelle vue ou où était le cadre, le
film, le porte-film, ce qui sortait de l'ordinaire (un bruit, une erreur).
Enregistrez les images numérisées en TIFF 48 bits (16 bits en niveaux de
gris) dans le même dossier : elles sont comparées à ce que lit plenka.

### Un scanner à plat

Tous sauf le premier partent de la même **numérisation de référence** et ne
changent qu'une chose, pour que chaque différence se voie :

> Dans le programme de numérisation, mode professionnel, porte-film, négatif
> couleur, couleur 48 bits, toutes les corrections désactivées (Digital
> ICE, suppression de la poussière, netteté, restauration des couleurs,
> correction du contre-jour). Un aperçu, puis un cadre d'une vue 35 mm
> au milieu du porte-film, numérisé à 3200 dpi (ou la plus haute
> résolution que votre scanner propose pour le film, si elle est
> inférieure).

**A. Mouvements**

- **A1** Démarrage à froid : le câble d'alimentation du scanner
  débranché 10 secondes ; lancez l'enregistrement, rebranchez, allumez,
  ouvrez le programme de numérisation, un aperçu, fermez le programme.
- **A2** La numérisation de référence.
- **A3** A2 à nouveau, sans rien changer.
- **A4** A2, le cadre tout en haut de la zone de film du porte-film.
- **A5** A2, le cadre tout en bas.
- **A6** A2, le cadre déplacé sur le côté seulement (une autre bande du
  porte-film).
- **A7** A2 avec un cadre deux fois plus haut (deux vues).
- **A8** A2 avec un cadre deux fois plus large.
- **A9** A2, annulée à mi-chemin avec le bouton Annuler du programme.
- **A10** Toute la zone de film à 300 dpi.

**B. Résolutions :** A2 à chacune de 400, 800, 1200, 1600, 2400, 4800
et 6400 dpi, celles que propose votre scanner. Nommez-les
`b-400dpi.pcapng`…

**C. Films**

- **C1** A2 en film positif (diapositives).
- **C2** A2 en niveaux de gris 16 bits.
- **C3** A2 avec le porte-film vide.
- **C4** A2 avec Digital ICE activé.

**D. Si vous avez le temps :** un petit cadre d'un document posé sur la
vitre à 300 et à 1200 dpi (porte-film retiré, le fond blanc remis dans
le couvercle).

**Si le temps manque :** A1 à A9, C3, C4 et la résolution que vous
utilisez le plus.

### Un scanner de film

Ici, le cadre compte peu : le scanner va à une vue et la lit. Ce que plenka
doit apprendre, c'est la place de chaque vue, la mise au point, la lumière,
l'infrarouge et les porte-films. La **numérisation de référence** :

> Dans le programme de numérisation, négatif couleur, couleur 48 bits, toutes
> les corrections désactivées (nettoyage infrarouge, suppression de la
> poussière, netteté, restauration des couleurs), mise au point automatique.
> La première vue de la bande, entière, à 2000 dpi ou à la résolution la plus
> proche que propose votre scanner.

Entre deux enregistrements, faites sortir le porte-film avec la commande
d'éjection du programme et remettez-le, sauf si la ligne dit autre chose :
chacun part ainsi du même endroit.

**F. Mouvements et porte-film**

- **F1** Démarrage à froid : le scanner éteint, le porte-film dehors ; lancez
  l'enregistrement, allumez, ouvrez le programme de numérisation, mettez le
  porte-film quand le scanner s'est tu, un aperçu de la première vue, éjectez
  le porte-film, fermez le programme.
- **F2** Un aperçu de la première vue, puis la numérisation de référence.
- **F3** La numérisation de référence à nouveau, sans aperçu.
- **F4** Un aperçu de chaque vue de la bande, une par une, dans l'ordre, de la
  première à la dernière. Si le programme ne fait que l'aperçu de toutes à la
  fois, faites ainsi et notez-le.
- **F5** La dernière vue, numérisée comme la référence.
- **F6** Aller et retour : un aperçu de la dernière vue, de la première, puis
  de la dernière à nouveau. Comparez les deux aperçus de la dernière : s'ils
  ne montrent pas la même partie du film, le porte-film glisse. Notez-le, et
  ne numérisez plus en revenant en arrière.
- **F7** La numérisation de référence, annulée à mi-chemin avec le bouton
  Annuler du programme, puis le porte-film éjecté.

**G. Lumière et infrarouge**

- **G1** La numérisation de référence avec le nettoyage infrarouge (Digital
  ICE, FARE, « Infrared clean »…), si votre scanner l'a.
- **G2** La même chose sur la dernière vue.
- **G3** Le porte-film **sans film**, avec l'infrarouge : la première vue
  numérisée trois fois de suite, la première fois juste après avoir allumé le
  scanner. On y voit la lampe chauffer, et si elle éclaire partout de la même façon.
- **G4** La numérisation de référence en film positif (diapositives), puis en
  niveaux de gris 16 bits : un fichier chacune, `g4-positive.pcapng` et
  `g4-gray.pcapng`.

**H. Résolutions :** la numérisation de référence à la plus basse, à la plus
haute et à une ou deux entre les deux, celles que propose votre scanner.
Nommez-les `h-4000dpi.pcapng`…

**I. Chaque autre porte-film que vous avez** (diapositives montées, APS,
panoramique) : avec du film ou des diapositives dedans, un aperçu de chaque
vue dans l'ordre, puis la première et la dernière numérisées avec
l'infrarouge ; ensuite, un aperçu de la première, le porte-film vide.
Nommez-les d'après le porte-film : `i-slides.pcapng`,
`i-slides-empty.pcapng`.

**Si le temps manque :** F1 à F6, G1 et G3, et le porte-diapositives si vous
en avez un.

## 7. Sécurité

- Ne débranchez jamais le scanner et ne l'éteignez pas pendant que son
  chariot ou son porte-film bouge.
- Ne tirez jamais sur un porte-film que le scanner a avalé et ne le retenez
  pas : éjectez-le depuis le programme. S'il ne sort pas, éteignez et rallumez
  le scanner, et voyez son mode d'emploi.
- Si le scanner fait un bruit qu'il ne fait pas d'habitude, éteignez-le.
- Enregistrez le scanner seul, ou ne gardez que ses messages comme
  ci-dessus : un enregistrement de tout le bus USB contient ce qu'ont
  envoyé les autres appareils, y compris les touches d'un clavier.

## 8. Envoyer

1. Compressez le dossier (enregistrements, `notes.txt`, images) en un
   seul fichier zip.
2. Déposez-le sur un service de partage (Google Drive, Dropbox,
   WeTransfer…) et créez un lien.
3. Dans votre ticket, écrivez que les enregistrements sont prêts. **Ne les
   joignez pas au ticket et n'y publiez pas le lien :** les
   enregistrements contiennent parfois le micrologiciel de votre scanner, qui
   appartient à son fabricant, et les tickets sont publics. La réponse vous dira
   où envoyer le lien en privé.

## 9. Un programme Windows sur un ordinateur Linux

C'est ainsi que le V600 et le FS4000US ont été enregistrés. Si le programme de
numérisation n'existe que pour Windows et que vous êtes sous Linux, Windows peut
tourner dans une machine virtuelle (virt-manager avec KVM), le scanner
lui étant confié : dans les réglages de la machine virtuelle, **Ajouter
un matériel → Périphérique USB hôte** (Add Hardware → USB Host Device),
le scanner. Installez le programme de numérisation dans Windows, et
enregistrez sous Linux comme à la section 4 ou 5 : Linux voit chaque
message que la machine virtuelle envoie au scanner. Le numéro de
l'appareil change quand la machine virtuelle prend le scanner et quand
elle le rend : lancez `lsusb` pendant que Windows l'a.
