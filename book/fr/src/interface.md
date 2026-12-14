# L'interface

```sh
plenka-gui 2026-014/     # un dossier de scans : 2026-014-01.tiff, 2026-014-02.tiff…
plenka-gui               # sans dossier : l'écran Numériser, pour un nouveau rouleau
```

La fenêtre a deux écrans, choisis en haut à gauche :

- **Rouleau** : la [table lumineuse](light-table.md) d'un rouleau
  numérisé, [ses vues une à une](frame-view.md), ses
  [informations](information.md), et l'[export](export.md) ;
- **Numériser** : [numériser un rouleau](scan-screen.md) dans le
  porte-film.

![La table lumineuse d'un rouleau](images/11-fr-roll.png)
*La table lumineuse : les vues du rouleau, et à droite les réglages de la vue 2.*

## La barre du haut

| | |
|---|---|
| **Rouleau**, **Numériser** | les deux écrans |
| champ du dossier, **Parcourir…**, **Ouvrir** | le dossier du rouleau : tapez-le, ou choisissez-le |
| **Récents** | un rouleau déjà ouvert |
| **Recalculer** | mesurer à nouveau chaque vue à partir des scans sur le disque, nouveaux compris, et refaire le rendu du rouleau |
| **Historique** | annuler, rétablir, et les versions des réglages gardées dans le rouleau (voir [Historique](information.md#historique)) |
| **?** | l'aide du clavier et de la souris (aussi <kbd>F1</kbd>), et la langue |
| **enregistré** | les réglages du rouleau sont sur le disque |
| **Exporter les positifs** | écrire les positifs (voir [Exporter](export.md)) |
| **Taille** | la taille des vues sur la table lumineuse (ou <kbd>Ctrl</kbd>+molette) |

En bas, **Rapport** déplie ce que le travail a dit : vues mesurées, vues
poussiéreuses, fichiers écrits, erreurs.

## Enregistrement

Il n'y a pas de bouton Enregistrer. Les réglages du rouleau vont dans
`plenka.toml` et ses informations dans `roll.toml`, dans le dossier du
rouleau, une seconde après le dernier changement (une fois le bouton de la
souris relâché), et quand la fenêtre se ferme ou qu'un autre rouleau
s'ouvre. La barre du haut affiche alors **enregistré**. `plenka convert`
lit les mêmes fichiers : la ligne de commande rend le rouleau exactement
comme l'interface le montre.

## Langue

L'interface est en anglais ou en français : la langue du système au
départ, puis celle choisie dans le menu **?**, gardée d'une fois sur
l'autre. Seul ce qui est affiché change : les clés et les valeurs écrites
dans `plenka.toml` et `roll.toml` restent en anglais, comme le rapport.
