# Votre premier rouleau

Mettez les bandes dans le porte-film, le porte-film sur la vitre, le
scanner sous tension, et rien d'autre ne s'en servant (fermez VueScan ou
Epson Scan).

## Avec l'interface

1. Lancez `plenka-gui` sans dossier : il s'ouvre sur **Numériser**.
2. **Ouvrir un rouleau…** puis **Parcourir…**, en haut à gauche, pour choisir ou créer le dossier
   du rouleau, par exemple `2026-014/` : les scans vont dans le rouleau
   ouvert.
3. Réglez **Film** (Négatif couleur, Négatif N&B ou Diapositive),
   **Format** (`135`, `6x7`… ou `auto`), la **Résolution**, et le
   **Nettoyage infrarouge** pour le film couleur.
4. **Aperçu** : le porte-film est numérisé à 100 dpi et les vues trouvées y
   sont dessinées, numérotées. Corrigez-les à la main si besoin.
5. **Numériser N vues**. Le rouleau s'ouvre sur la table lumineuse, et
   chaque vue y apparaît dès qu'elle est numérisée.
6. Ajustez les réglages du rouleau à droite, ceux d'une vue si elle en a
   besoin, puis **Exporter les positifs** : ils sont écrits dans
   `2026-014/tiff/`, ou les dossiers des [recettes](export.md#recettes)
   cochées.

Plus de bandes que le porte-film n'en prend ? Chargez les suivantes et
revenez à **Numériser** : le lot suivant est numéroté à la suite des vues
déjà là.

## Avec la ligne de commande

```sh
# Négatifs couleur, avec nettoyage infrarouge
plenka scan-frames --film color --ice -o 2026-014/

# Bandes suivantes du même rouleau : numérotées à la suite du premier lot
plenka scan-frames --film color --ice -o 2026-014/ --convert --contact-sheet
```

`--convert` sur le dernier lot convertit tout le rouleau d'un coup
(convertissez à la fin seulement, pour que le rouleau soit analysé
ensemble). Les positifs sont écrits par les
[recettes](export.md#recettes) du rouleau, dans `2026-014/tiff/` par
défaut, en `2026-014-01.tiff`… (d'après le numéro du rouleau, voir
[Noms](export.md#noms)).

Autres films :

```sh
plenka scan-frames --film bw --convert --dust -o rouleau2/   # N&B, poussières retirées
plenka scan-frames --film slide --convert -o diapos/         # diapositives
```

## Plus tard

Les scans bruts gardent tout. Rouvrez le dossier avec
`plenka-gui 2026-014/`, changez les réglages et exportez à nouveau, ou
lancez `plenka convert` sur les scans : voir [Convertir](converting.md).
