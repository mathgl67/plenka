# L'onglet Export

**Exporter les positifs** écrit les positifs dans le dossier du rouleau,
comme le ferait [`plenka convert`](converting.md), avec les informations
du rouleau écrites dans chacun. Ce qui est écrit vient de **recettes** :
chaque recette est un format, une taille et un espace couleur, et écrit
dans son propre dossier du rouleau. Un rouleau peut être exporté par
plusieurs à la fois : des TIFF pleine taille dans `tiff/` et des JPEG de
1920 pixels dans `jpeg-1920/`, par exemple.

L'onglet **Export** du panneau latéral règle l'export du rouleau ; il est
enregistré dans `plenka.toml` avec les autres réglages. Ses sections :
**Positifs** (les noms et les recettes), **Planche contact**, **Vues** (le
rouleau entier ou la sélection), et **Fichiers** (où ils vont), puis le
bouton de l'export. <kbd>Ctrl</kbd>+<kbd>E</kbd> exporte aussi le rouleau
entier.

![L'onglet Export](images/export.webp)
*L'onglet Export, une planche contact demandée.*

| Réglage | |
|---|---|
| **Nom** | le nom des positifs, `{number}-{frame}` par défaut : voir [Noms](exporting.md#noms) |
| **Recettes** | une case par recette : celles cochées exportent le rouleau (la clé `export` de `plenka.toml`) ; aucune cochée, les recettes exportées par défaut |
| **Recettes…** | la fenêtre des recettes : voir [Recettes](exporting.md#recettes) |
| **Signatures…** | la fenêtre des signatures : voir [Signatures et filigranes](exporting.md#signatures-et-filigranes) |
| **Vue N** | montrée pour la vue sélectionnée quand une recette signe : signée selon les recettes, par une autre signature, ou non signée (sa clé `signature`) |
| **Faire une planche contact** | aussi `<numéro>-contact.pdf` à la racine du rouleau, avec les vues par bande (**Par bande**), le sens des bandes (**Bandes**) et celui de la page (**Page**) |

**Fichiers** montre où vont les fichiers : le premier fichier de chaque
recette et la planche contact. Après un export, le rapport liste les
fichiers et les vues poussiéreuses, et une version des réglages est gardée
dans l'[historique](history.md#les-versions-précédentes).

Quand le dossier d'une recette contient déjà des fichiers (un export
précédent), **Exporter les positifs** demande d'abord : **Mettre à
la corbeille et exporter** envoie ces dossiers à la corbeille du système,
avec tout ce qu'ils contiennent (vos fichiers aussi), puis écrit les positifs, si bien qu'aucun
fichier de l'export précédent ne reste parmi les nouveaux (une vue retirée
depuis, un ancien nom) ; **Annuler** laisse tout tel quel. Un dossier qui
contient les scans du rouleau ou son `plenka.toml` n'est jamais vidé :
l'export s'arrête et le rapport dit pourquoi. De même là où il n'y a pas de
corbeille (certains disques réseau) : videz le dossier vous-même.

## Quelques vues seulement

[Sélectionnez les vues](light-table.md#plusieurs-vues-à-la-fois), puis
choisissez **Sélection** sous **Vues**, ou **Exporter la sélection**
au-dessus de la table lumineuse, ou l'export dans le menu d'une vue. Seuls
leurs positifs sont écrits :

- chacun est le même que dans un export du rouleau entier, dont l'analyse
  sert toujours ;
- les dossiers ne sont pas vidés : les fichiers de ces vues sont remplacés,
  les autres restent ;
- la planche contact, qui montre le rouleau entier, est laissée telle
  quelle.

**Exporter les positifs** dans la barre du haut et
<kbd>Ctrl</kbd>+<kbd>E</kbd> exportent toujours le rouleau entier, quelle
que soit la sélection.
