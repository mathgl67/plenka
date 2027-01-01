# Annuler, et revenir à une version précédente

Les scans ne sont jamais modifiés (tout au plus renommés) : tout ce que vous
faites à un rouleau peut être défait.

## Annuler

<kbd>Ctrl</kbd>+<kbd>Z</kbd> annule un changement,
<kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>Z</kbd> (ou <kbd>Ctrl</kbd>+<kbd>Y</kbd>)
le rétablit ; les deux flèches de la barre aussi. Un message dit ce
qui a changé, et sur quelles vues : *annulé : contraste, rouleau entier*. Après une
suppression de vues, annuler rend leurs réglages, pas leurs scans, qui sont
dans la corbeille du système.

Pour défaire un seul réglage, double-cliquez sur son nom : il revient à sa
valeur par défaut (celui d'une vue, à celle du rouleau). **Réinitialiser la
vue** ramène tous les réglages de la vue à ceux du rouleau.

## Les versions précédentes

**Historique**, dans le menu du rouleau, garde des versions de `plenka.toml` et `roll.toml` dans le
dossier `.plenka/history/` du rouleau :

- une à l'ouverture du rouleau (tel qu'il était avant) ;
- une à chaque export ;
- une avant une restauration, ou avant que les vues soient
  [renumérotées](light-table.md#renuméroter-les-vues) ;
- les versions gardées sous un nom : tapez un nom à côté de **Version**,
  puis **Garder**. Elles ne sont jamais supprimées.

Les versions automatiques ne sont gardées que si quelque chose a changé,
les 50 plus récentes. **Restaurer** ramène une version (et l'on peut annuler la restauration).

## Tout mesurer à nouveau

**Recalculer**, dans le menu du rouleau en haut à gauche, mesure à nouveau chaque vue à partir
des scans sur le disque, en prenant les scans arrivés dans le dossier
depuis (un lot numérisé en ligne de commande, par exemple), puis refait le
rendu du rouleau.
