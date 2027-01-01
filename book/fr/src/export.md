# Exporter

L'export écrit les positifs dans le dossier du rouleau,
comme le ferait [`plenka convert`](converting.md), avec les informations
du rouleau écrites dans chacun. Ce qui est écrit vient de **recettes** :
chaque recette est un format, une taille et un espace couleur, et écrit
dans son propre dossier du rouleau. Un rouleau peut être exporté par
plusieurs à la fois : des TIFF pleine taille dans `tiff/` et des JPEG de
1920 pixels dans `jpeg-1920/`, par exemple.

**Exporter**, dernière étape de la colonne de gauche (ou <kbd>Ctrl</kbd>+<kbd>E</kbd>),
le règle : **Ce qui sera écrit**, la **Signature et bordure** qui l'habillent, et
**Où**. Le bouton dessous dit combien de vues et par quelles recettes ;
<kbd>Ctrl</kbd>+<kbd>E</kbd> pressé à nouveau fait ce qu'il dit. Tout cela est
enregistré dans `plenka.toml` avec les autres réglages.

![Exporter](images/export.webp)
*Exporter, une planche contact demandée.*

| Réglage | |
|---|---|
| **Nom** | le nom des positifs, `{number}-{frame}` par défaut : voir [Noms](exporting.md#noms) ; **Insérer un champ** en ajoute un à la fin |
| **Recettes** | une case par recette, ce qu'elle écrit sous son nom : celles cochées exportent le rouleau (la clé `export` de `plenka.toml`) ; sans cette clé, les recettes exportées par défaut. Aucune cochée, rien ne peut être exporté |
| **Modifier…** | sous les recettes : la fenêtre des recettes : voir [Recettes](exporting.md#recettes) |
| **Signature**, **Bordure** | la [signature](signatures.md#signatures-et-filigranes) et la [bordure](signatures.md#bordures) du rouleau, aucune par défaut (les clés `signature` et `border` de `plenka.toml`) ; **Modifier…** ouvre la fenêtre des vôtres |
| **sur :** | avec deux recettes ou plus : les fichiers qui la prennent, tous par défaut (les clés `signature-on` et `border-on`) ; jamais un DNG |
| **la vue N a la sienne** | les vues dont la signature ou la bordure n'est pas celle du rouleau ; **Comme le rouleau** les y ramène. Pour en donner une à quelques vues : sélectionnez-les, ou passez par leur menu (clic droit) |
| **Vu comme** | quand les recettes ne donnent pas toutes la même chose : celle dont les vues montrent les fichiers |
| **Planche contact (PDF)** | aussi `<numéro>-contact.pdf` à la racine du rouleau, avec les **Vues par bande**, le sens des bandes (**Bandes**) et celui de la page (**Page**) |

À cette étape, les vues sont montrées avec leur signature et
leur bordure, sur la planche et en grand, telles que l'export les
écrira.

**Où** montre les fichiers : le premier fichier de chaque
recette et la planche contact. Après un export, le panneau dit combien de fichiers
ont été écrits et en combien de temps, avec un bouton pour ouvrir
chaque dossier et un pour la planche contact ; le rapport liste les fichiers et les vues poussiéreuses, et une version des réglages est gardée
dans l'[historique](history.md#les-versions-précédentes).

Un export du rouleau entier remplace les fichiers qu'il écrit, et eux seuls :
ceux d'un export précédent vont à la corbeille du système. Là où il n'y a pas
de corbeille (certains disques réseau), l'export s'arrête et le rapport dit
pourquoi : retirez-les vous-même.

Les autres fichiers de ces dossiers restent : ceux d'une vue retirée depuis ou
d'un ancien nom, ou les vôtres. **Où** les compte ; **Mettre à la
corbeille…** les liste, puis les y envoie une fois que vous l'acceptez. Un
dossier qui contient des scans du rouleau ou un `plenka.toml` est laissé de côté.

## Quelques vues seulement

[Sélectionnez les vues](light-table.md#plusieurs-vues-à-la-fois) à
cette étape : le panneau passe en ambre et le bouton les compte. Plusieurs vues
sélectionnées avant d'y venir le restent.
L'export du menu d'une vue fait de même. **Tout le rouleau** les reprend toutes. Seuls
leurs positifs sont écrits :

- chacun est le même que dans un export du rouleau entier, dont l'analyse
  sert toujours ;
- les fichiers de ces vues sont remplacés, sans passer par la corbeille ; les
  autres restent ;
- la planche contact, qui montre le rouleau entier, est laissée telle
  quelle.
