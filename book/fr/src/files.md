# Où sont vos fichiers

plenka n'a ni catalogue ni base de données : un rouleau est un dossier, et ce
qui sert à tous les rouleaux est dans votre dossier de configuration.

## Le dossier d'un rouleau

| Fichier | |
|---|---|
| `01.tiff`, `02.tiff`… | les scans bruts : [ce qu'il faut garder](conversion.md#ce-que-contient-le-scan) |
| `01-ir.tiff`… | leurs passes infrarouges |
| `01-raw.dng`… | les raws d'appareil photo dont ils viennent ([`--keep-raw`](importing.md#film-photographié-avec-un-appareil-numérique)) |
| `preview.tiff`, `preview-frames.tiff` | l'aperçu du porte-film, seul et avec les vues trouvées |
| `plenka.toml` | [les réglages](settings-file.md) du rouleau et de ses vues |
| `roll.toml` | [ses informations](roll-information.md) |
| `tiff/`, `jpeg/`… | les positifs, un dossier par [recette](exporting.md#recettes) |
| `2026-014-contact.pdf` | la [planche contact](contact-sheet.md) |
| `scans.par2`, `scans.vol….par2` | la [protection des scans](protecting.md) |
| `.plenka/` | les [versions précédentes](history.md#les-versions-précédentes) des réglages, et ce dont plenka se souvient pour ce rouleau |

Un rouleau se déplace, se copie ou se renomme comme n'importe quel dossier.

## Votre dossier de configuration {#configuration}

| Système | Dossier |
|---|---|
| Linux | `~/.config/plenka/` (ou `$XDG_CONFIG_HOME/plenka/`) |
| Linux, [Flatpak](install.md#flatpak) | `~/.var/app/io.github.mathgl67.plenka/config/plenka/` |
| macOS | `~/Library/Application Support/plenka/` |
| Windows | `%APPDATA%\plenka\` |

Ce qu'il contient :

| Fichier | |
|---|---|
| [`recipes.toml`](recipes-file.md) | vos recettes d'export |
| [`signatures.toml`](signatures-file.md) | vos signatures |
| [`borders.toml`](borders-file.md) | vos bordures |
| [`presets.toml`](presets-file.md) | vos préréglages |
| [`curves.toml`](#curvestoml--vos-courbes) | vos courbes |
| [`keys.toml`](#keystoml--vos-touches) | les touches que vous avez changées |
| `v600-firmware.bin` | [le micrologiciel du V600](scanners.md#le-perfection-v600), si vous l'avez donné |
| `perf/` | les [statistiques](performance.md), 14 jours |

Un fichier n'est là qu'une fois quelque chose enregistré. Tous les `.toml`
peuvent être modifiés à la main, [même pendant que plenka est
ouvert](recipes-file.md#changed-by-hand).

L'interface garde à part ses préférences, les rouleaux déjà ouverts et la taille
de sa fenêtre, dans `app.ron` : dans `~/.local/share/plenka/` sous Linux, dans
le dossier de configuration sous macOS, dans son dossier `data\` sous Windows.
Sans lui, elle repart de ses valeurs par défaut.

## curves.toml : vos courbes

Les courbes enregistrées sous un nom ([La courbe](tone.md#la-courbe)) sont dans
une table `[curves]` :

```toml
[curves]
"S doux" = "0.2:0.16,0.8:0.86"
"noirs relevés" = "0:0.05,0.5:0.5"
```

Les points s'écrivent comme pour
[`--curve`](converting.md#les-valeurs-de---curve). Un nom ne peut pas être celui
d'une courbe classique, ni `none`. En ligne de commande, donnez les points : le
nom d'une courbe à vous n'y est pas connu.

## keys.toml : vos touches

Les touches changées dans la fenêtre de <kbd>F1</kbd> ([Changer une
touche](keyboard.md#changer-une-touche)) sont dans une table `[keys]`, une liste par action :

```toml
[keys]
crop = ["K"]
undo = ["Ctrl+Z", "F2"]
masks = []                      # sans touche
```

Seules les actions changées y sont : retirez une ligne, et l'action retrouve ses touches
d'origine. Changez une touche dans la fenêtre pour voir le nom que son action porte ici. `Ctrl`
est <kbd>Cmd</kbd> sur un Mac. Le rapport (menu **?**) dit les noms et les touches que plenka ne
connaît pas, et les touches données deux fois.

## Que sauvegarder

- **Les dossiers des rouleaux, en entier.** Les scans ne se refont pas sans le
  film ; `plenka.toml` et `roll.toml` portent votre travail. Les positifs peuvent
  être exportés à nouveau.
- **Le dossier de configuration**, pour retrouver vos recettes, signatures,
  bordures, préréglages, courbes et touches sur un autre ordinateur.

Une copie abîmée se répare si le rouleau est [protégé](protecting.md).
