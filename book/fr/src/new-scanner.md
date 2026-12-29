# Faire prendre en charge votre scanner

plenka parle à un scanner comme le fait le programme d'Epson. Pour un
modèle qu'il ne connaît pas encore, c'est un enregistrement de ce que le
programme d'Epson dit au scanner pendant qu'il numérise qui permet à
plenka de l'apprendre. La Perfection V600 a été ajoutée ainsi.

Si votre scanner est déjà dans la liste de [Tester votre
scanner](testing.md), suivez plutôt cette page-là : elle est plus courte.

Cette page explique comment faire ces enregistrements et les envoyer.
Aucune connaissance en programmation n'est nécessaire : vous installez un
programme gratuit, Wireshark, qui enregistre ce qui passe par le câble
USB, et vous numérisez comme d'habitude. Comptez environ une heure. Les
enregistrements ne changent rien sur votre ordinateur ni sur votre
scanner.

## 1. D'abord, ouvrir un ticket

Certains modèles n'ont besoin que d'une ligne ajoutée à plenka, sans
enregistrement. Avant d'y passer une heure, demandez :

1. Trouvez l'identifiant USB de votre scanner. Ce sont deux groupes de
   quatre caractères, le premier étant `04b8` pour Epson :
   - avec plenka : lancez `plenka list`, qui affiche par exemple
     `04b8:013a@2  bus 3 addr 8  unknown (EPSON Scanner)` ;
   - sous Linux sans plenka : `lsusb`, la ligne « Seiko Epson » ;
   - sous Windows sans plenka : Gestionnaire de périphériques, le scanner
     (sous « Périphériques d'images »), Propriétés → Détails → ID du
     matériel : `VID_04B8&PID_013A` donne `04b8:013a`.
2. Ouvrez un ticket sur <https://github.com/mathgl67/plenka/issues/new/choose>
   avec le modèle « A new scanner » : votre modèle, son identifiant, le
   système de votre ordinateur.

La réponse dira si des enregistrements sont nécessaires. Si oui,
continuez.

## 2. Avant d'enregistrer

- **Le programme d'Epson** doit fonctionner avec votre scanner sur cet
  ordinateur : Epson Scan ou Epson Scan 2 sous Windows ; Epson Scan 2
  sous Linux (à télécharger sur le site d'assistance d'Epson pour votre
  modèle, avec son « non-free plugin » si le site en propose un). Des
  enregistrements de VueScan aident aussi, comme seconde source.
- **Sous Windows, si vous avez installé WinUSB pour plenka avec Zadig**,
  le programme d'Epson ne voit plus le scanner. Rendez-lui son pilote :
  Gestionnaire de périphériques, le scanner, Désinstaller l'appareil,
  cochez « Supprimer le pilote », puis débranchez le scanner et
  rebranchez-le.
- **Une bande de négatifs couleur** dans le porte-film 35 mm, celui que
  vous utilisez. Six vues, c'est le mieux : le haut et le bas du
  porte-film servent.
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
4. Faites avec le programme d'Epson ce que demande la liste de la
   section 6.
5. Attendez une dizaine de secondes après que le chariot du scanner est
   revenu et s'est tu, puis cliquez sur le carré rouge (arrêt) de
   Wireshark.
6. **Fichier → Enregistrer sous** (File → Save As), dans votre dossier,
   type « pcapng », au nom de la ligne de la liste :
   `a1-cold-start.pcapng`.

USBPcap n'a pas encore été essayé avec les outils de plenka : faites le
premier enregistrement (A1), envoyez-le seul et attendez la réponse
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
3. Faites avec le programme d'Epson ce que demande la liste de la
   section 6.
4. Attendez une dizaine de secondes après que le chariot du scanner est
   revenu et s'est tu, puis cliquez sur le carré rouge (arrêt).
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
soient les options : c'est la limite du système. Cela a suffi pour la
V600 ; USBPcap, sous Windows, les garde entiers.

## 6. Quoi enregistrer

Un fichier par ligne. Tous sauf le premier partent de la même
**numérisation de référence** et ne changent qu'une chose, pour que
chaque différence se voie :

> Dans le programme d'Epson, mode professionnel, porte-film, négatif
> couleur, couleur 48 bits, toutes les corrections désactivées (Digital
> ICE, suppression de la poussière, netteté, restauration des couleurs,
> correction du contre-jour). Un aperçu, puis un cadre d'une vue 35 mm
> au milieu du porte-film, numérisé à 3200 dpi (ou la plus haute
> résolution que votre scanner propose pour le film, si elle est
> inférieure).

Avant chacun, lancez l'enregistrement ; après, arrêtez et enregistrez.

**A. Mouvements**

- **A1** Démarrage à froid : le câble d'alimentation du scanner
  débranché 10 secondes ; lancez l'enregistrement, rebranchez, allumez,
  ouvrez le programme d'Epson, un aperçu, fermez le programme.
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
vitre à 300 et à 1200 dpi (porte-film retiré, le cache blanc remis dans
le capot).

**Si le temps manque :** A1 à A9, C3, C4 et la résolution que vous
utilisez le plus.

Pour chaque fichier, notez dans un fichier texte `notes.txt` : le
programme et sa version, la résolution, où était le cadre, le film, le
porte-film, ce qui sortait de l'ordinaire (un bruit, une erreur).
Enregistrez les images numérisées en TIFF 48 bits (16 bits pour C2) dans
le même dossier : elles sont comparées à ce que lit plenka.

## 7. Sécurité

- Ne débranchez jamais le scanner et ne l'éteignez pas pendant que son
  chariot bouge.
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
   enregistrements contiennent le micrologiciel de votre scanner, qui
   appartient à Epson, et les tickets sont publics. La réponse vous dira
   où envoyer le lien en privé.

## 9. Un programme Windows sur un ordinateur Linux

C'est ainsi que la V600 a été enregistrée. Si le programme d'Epson
n'existe que pour Windows et que vous êtes sous Linux, Windows peut
tourner dans une machine virtuelle (virt-manager avec KVM), le scanner
lui étant confié : dans les réglages de la machine virtuelle, **Ajouter
un matériel → Périphérique USB hôte** (Add Hardware → USB Host Device),
le scanner Epson. Installez le programme d'Epson dans Windows, et
enregistrez sous Linux comme à la section 4 ou 5 : Linux voit chaque
message que la machine virtuelle envoie au scanner. Le numéro de
l'appareil change quand la machine virtuelle prend le scanner et quand
elle le rend : lancez `lsusb` pendant que Windows l'a.
