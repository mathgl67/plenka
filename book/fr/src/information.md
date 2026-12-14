# Informations et historique

## Informations

L'onglet **Informations**, à côté de **Réglages**, édite ce que l'on sait
du rouleau et de la vue sélectionnée : appareil, objectifs, film,
développement, dates, lieux, notes. C'est enregistré dans `roll.toml`,
imprimé sur la [planche contact](contact-sheet.md) et écrit dans chaque
positif en XMP. <kbd>Ctrl</kbd>+<kbd>I</kbd> l'ouvre depuis n'importe où,
prêt à la saisie dans son premier champ ; pressé à nouveau, même en cours
de saisie, il revient aux réglages.

![L'onglet Informations](images/8-information.png)
*Les informations du rouleau ; les champs d'une vue montrent la valeur du rouleau en grisé (capture en anglais).*

Le champ d'une vue montre en grisé la valeur du rouleau tant que la vue
n'a pas la sienne. Les listes (objectifs, filtres) sont séparées par des
virgules. Le fichier garde ses commentaires et sa mise en page : il peut
aussi être édité à la main, ses champs sont dans
[roll.toml](roll-information.md). **Libellés de la planche** est la
langue imprimée sur la planche contact, pas celle de l'interface.

## Annuler

<kbd>Ctrl</kbd>+<kbd>Z</kbd> annule un changement,
<kbd>Ctrl</kbd>+<kbd>Maj</kbd>+<kbd>Z</kbd> (ou <kbd>Ctrl</kbd>+<kbd>Y</kbd>)
le rétablit. Les deux sont aussi dans le menu **Historique**.

## Historique

**Historique** garde des versions de `plenka.toml` et `roll.toml` dans le
dossier `.plenka/history/` du rouleau :

- une à l'ouverture du rouleau (tel qu'il était avant) ;
- une à chaque export ;
- une avant une restauration ;
- les versions gardées sous un nom : tapez un nom à côté de **Version**,
  puis **Garder**. Elles ne sont jamais supprimées.

Les versions automatiques ne sont gardées que si quelque chose a changé,
les 50 plus récentes. **Restaurer** ramène une version (et annuler annule
la restauration).

## Recalculer

**Recalculer** dans la barre du haut mesure à nouveau chaque vue à partir
des scans sur le disque, en prenant les scans arrivés dans le dossier
depuis (un lot numérisé en ligne de commande, par exemple), puis refait le
rendu du rouleau.
