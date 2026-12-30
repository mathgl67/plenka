# Installer

Téléchargez plenka, puis donnez-lui le scanner : un réglage du système, à
faire une seule fois.

## Télécharger ou compiler

Chaque [version sur GitHub](https://github.com/mathgl67/plenka/releases) a
des archives pour Linux (x86_64), macOS (Apple Silicon) et Windows
(x86_64), avec les deux programmes, `plenka` et `plenka-gui`. Pour macOS,
il y a aussi une image disque (`.dmg`) avec l'interface sous forme
d'application : voir [macOS](#macos) ; pour Linux, un [Flatpak](#flatpak).

Pour essayer la suite, la
[nightly](https://github.com/mathgl67/plenka/releases/tag/nightly) a les
mêmes archives, compilées depuis la branche principale et moins éprouvées.
`plenka --version`, ou le menu **?** de l'interface, montre la version et
le commit de la nightly : donnez-les en signalant un problème. Le
[journal des versions](https://github.com/mathgl67/plenka/blob/main/CHANGELOG.md)
(en anglais) dit ce que chaque version change.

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
sudo cp 60-plenka.rules /etc/udev/rules.d/        # dans le dossier de l'archive
sudo cp udev/60-plenka.rules /etc/udev/rules.d/   # ou dans les sources
sudo udevadm control --reload
```

Après `cargo install`, qui ne la donne pas, prenez-la d'abord dans
[les sources](https://raw.githubusercontent.com/mathgl67/plenka/main/udev/60-plenka.rules).

La règle vaut aussi pour les appareils Nikon et Fujifilm
[pilotés par USB](scan-screen.md#par-usb--un-nikon-ou-un-fujifilm-piloté-par-plenka). Installée
avant la version 0.6.0, elle ne les a pas : installez-la à nouveau.

Pour avoir plenka dans les menus de votre bureau, avec son icône (sous
Wayland, la fenêtre n'en a pas sans cela), lancez une fois :

```sh
./install.sh                                   # dans le dossier de l'archive
linux/install.sh target/release/plenka-gui     # dans les sources
```

Relancez-le si vous déplacez le programme ; `install.sh --remove` retire
plenka des menus.

### Linux, avec Flatpak {#flatpak}

Le fichier `.flatpak` contient les deux programmes et met plenka dans les menus.
Il demande Flatpak 1.16 ou plus récent et [Flathub](https://flathub.org/setup), d'où
vient son environnement d'exécution. Un Flatpak ne peut pas donner lui-même accès au
scanner : installez la règle udev qu'il contient, puis débranchez et rebranchez le
scanner.

```sh
flatpak install --user plenka-*.flatpak
flatpak run --command=cat io.github.mathgl67.plenka /app/share/plenka/60-plenka.rules | sudo tee /etc/udev/rules.d/60-plenka.rules
sudo udevadm control --reload
```

- La ligne de commande est `flatpak run --command=plenka io.github.mathgl67.plenka`,
  suivie de `list`, `convert`…
- Il voit votre dossier personnel et les disques sous `/run/media`, `/media` et `/mnt`.
- Ses réglages sont à lui, dans [un autre dossier](files.md#configuration) :
  copiez-y vos fichiers pour retrouver vos recettes, signatures et préréglages.
- Il ne se met pas à jour tout seul : installez par-dessus le fichier de la version
  suivante.

### macOS

Ouvrez le `.dmg` et glissez **plenka** dans **Applications**.

L'application n'est pas signée par un développeur connu d'Apple : macOS
refuse de l'ouvrir la première fois. Autorisez-la une fois :

1. Ouvrez plenka, et fermez le message.
2. Dans *Réglages Système > Confidentialité et sécurité*, vers le bas,
   cliquez sur **Ouvrir quand même**, puis confirmez.

Pour la ligne de commande, prenez le `.tar.gz` et retirez une fois la
quarantaine de ses programmes :

```sh
xattr -d com.apple.quarantine plenka plenka-gui
```

Les téléchargements sont pour Apple Silicon (M1 et suivants). Sur un Mac
Intel, compilez plenka avec `cargo install`, comme plus haut ; cela n'a pas
été essayé.

> [!NOTE]
> Si le scanner ne s'ouvre pas (« exclusive access »), un autre programme
> le tient : voir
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

### Perfection V600

Ce scanner demande une chose de plus, son micrologiciel, que plenka ne peut
pas fournir : voir [sa page](scanners.md#le-perfection-v600).

## Vérifier

```sh
plenka list     # le scanner doit apparaître
plenka info     # et répondre
```

Si `plenka info` ne répond pas, voir [Dépannage](troubleshooting.md).

Ensuite : [votre premier rouleau](quick-start.md).
