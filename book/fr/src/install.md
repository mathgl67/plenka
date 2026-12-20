# Installation

## Télécharger ou compiler

Chaque [version sur GitHub](https://github.com/mathgl67/plenka/releases) a
des archives pour Linux (x86_64), macOS (Apple Silicon) et Windows
(x86_64), avec les deux programmes, `plenka` et `plenka-gui`.

Pour essayer la suite, la
[nightly](https://github.com/mathgl67/plenka/releases/tag/nightly) a les
mêmes archives, compilées depuis la branche principale et moins éprouvées.
`plenka --version`, ou le menu **?** de l'interface, montre la version et
le commit de la nightly : donnez-les en signalant un problème.

Pour les compiler depuis les sources (Rust 1.96 ou plus récent),
installez-les depuis crates.io :

```sh
cargo install plenka-cli plenka-gui
```

ou compilez un dépôt cloné :

```sh
git clone https://github.com/mathgl67/plenka
cd plenka
cargo build --release      # target/release/plenka et target/release/plenka-gui
```

## Donner le scanner à plenka

plenka ouvre le scanner directement en USB : le système doit le lui
permettre.

### Linux

Installez la règle udev (elle est dans l'archive, et dans `udev/` dans les
sources), puis débranchez et rebranchez le scanner :

```sh
sudo cp udev/60-plenka.rules /etc/udev/rules.d/
sudo udevadm control --reload
```

### macOS

Les programmes ne sont pas signés. Retirez la quarantaine une fois :

```sh
xattr -d com.apple.quarantine plenka plenka-gui
```

> [!NOTE]
> La numérisation sous macOS n'a pas encore été essayée. La conversion
> fonctionne. Si le scanner ne s'ouvre pas (« exclusive access »), un
> autre programme le tient : voir
> [Dépannage](troubleshooting.md#macos---could-not-open-interface-for-exclusive-access-).

### Windows

plenka parle au scanner par le pilote générique **WinUSB** de Microsoft,
pas par celui d'Epson. `plenka list` montre sur quel pilote est le scanner.

1. Téléchargez [Zadig](https://zadig.akeo.ie/).
2. *Options > List All Devices*, choisissez le scanner (ID USB `04B8 0151`
   pour le V850), **WinUSB**, puis **Replace Driver**.

> [!WARNING]
> Avec WinUSB, Epson Scan 2 et VueScan ne voient plus le scanner, jusqu'à
> ce que le pilote d'Epson soit remis.

Pour remettre le pilote d'Epson (Zadig ne le peut pas : il n'installe que
des pilotes génériques), passez par le Gestionnaire de périphériques :

1. Trouvez le scanner, maintenant sous *Périphériques USB (Universal Serial
   Bus)*, ouvrez-le, onglet *Pilote*, **Restaurer le pilote**.
2. Si ce bouton est grisé : clic droit sur le scanner, **Désinstaller
   l'appareil**, cochez *Tenter de supprimer le pilote de ce périphérique*,
   puis débranchez et rebranchez le scanner. Windows réinstalle le pilote
   d'Epson (sinon, réinstallez Epson Scan 2).

Pour revenir à plenka, refaites le passage par Zadig.

Depuis la 0.2.0, rien d'autre n'est nécessaire ; la 0.1.0 a
besoin de `vc_redist.x64.exe` de Microsoft.

## Le micrologiciel du Perfection V600

Le V600 oublie son micrologiciel quand on l'éteint : c'est le programme
qui numérise qui le lui envoie. Il appartient à Epson, plenka ne le
fournit donc pas. Donnez-le une fois :

```sh
plenka dev v600 --firmware v600-firmware.bin
```

plenka vérifie le fichier, le garde dans son dossier de configuration
(`~/.config/plenka/` sous Linux) et l'envoie ensuite tout seul, depuis
l'interface aussi. Le seul moyen connu d'avoir ce fichier est de l'extraire
d'une capture USB de VueScan ou d'Epson Scan commencée scanner tout juste
allumé : `captures/usbseq.py --firmware`, dans les sources, le fait.

Ce qui marche avec le V600 pour l'instant : le film dans le porte-film, à
toute résolution jusqu'à 6400 dpi ; les négatifs couleur avec ou sans
infrarouge, les diapositives et le N&B. Essayés sur un scanner : les négatifs
couleur avec infrarouge et le N&B, à 2400 et 3200 dpi, dans les porte-films
35 mm et 120, depuis l'interface aussi. Les diapositives, 1600 et 6400 dpi
n'ont été vérifiés que sur des captures USB d'Epson Scan. Les documents sur
la vitre (numérisation en réflexion) ne sont pas encore pris en charge. Le scanner lit à 1600, 3200 ou 6400 dpi et plenka réduit
l'image à ce que vous demandez : jusqu'à 1600 dpi c'est le plus rapide,
au-dessus de 3200 c'est environ trois fois plus long qu'à 3200 pour peu de
détail en plus. L'infrarouge est toujours lu à 3200 dpi : avec lui, une
résolution plus basse n'est pas plus rapide. Retirez le fond blanc du
couvercle.

> plenka commande lui-même le moteur du V600, et c'est nouveau : restez à
> côté du scanner, et éteignez-le au moindre bruit inhabituel.

## Vérifier

```sh
plenka list     # le scanner doit apparaître
plenka info     # et répondre
```

Si `plenka info` ne répond pas, voir [Dépannage](troubleshooting.md).
