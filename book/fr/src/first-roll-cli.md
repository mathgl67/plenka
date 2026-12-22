# Le même en ligne de commande

Le [premier rouleau](quick-start.md) encore, dans un terminal. Les deux
programmes lisent et écrivent les mêmes fichiers : un rouleau numérisé ici
s'ouvre dans l'interface, et inversement.

## 1. Vérifier le scanner

```sh
plenka info
```

La commande doit afficher le nom du scanner et ce qu'il sait faire. Sinon,
voir [Dépannage](troubleshooting.md).

## 2. Regarder avant de numériser

```sh
plenka scan-frames --film color --dry-run -o 2026-014/
```

`--dry-run` fait seulement l'aperçu du porte-film et trouve les vues.
Ouvrez `2026-014/preview-frames.tiff` pour les voir dessinées. Des vues
manquées, ou deux prises pour une ? Donnez le format, `--frame-size 135` :
voir [Numériser un rouleau entier](scan-rolls.md).

## 3. Numériser

```sh
# Bandes 1 à 3, avec une passe infrarouge pour les poussières
plenka scan-frames --film color --ice -o 2026-014/

# Chargez les bandes 4 à 6 et relancez : les numéros continuent
plenka scan-frames --film color --ice -o 2026-014/
```

En noir et blanc : `--film bw`, sans `--ice`. Pour des diapositives :
`--film slide`.

## 4. Convertir

```sh
plenka convert 2026-014/
```

Les positifs vont dans `2026-014/tiff/`. Convertissez une fois toutes les
bandes numérisées : [le rouleau entier est analysé
ensemble](conversion.md).

## 5. Régler, et convertir à nouveau

Essayez des options sur la ligne de commande, puis gardez les bonnes dans
le [`plenka.toml`](settings-file.md) du rouleau, pour qu'il soit toujours
rendu de la même façon :

```toml
contrast = 0.2
vibrance = 0.3

[frames.7]
exposure = 1.2      # cette vue seulement
```

```sh
plenka convert 2026-014/ --export jpeg --contact-sheet
```

Toutes les options sont dans [plenka convert](converting.md).
