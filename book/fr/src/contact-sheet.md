# Faire une planche contact

Une planche contact est une page A4 du rouleau, en PDF, à imprimer et à
ranger avec les négatifs.

![Une planche contact](images/contact-sheet.webp)
*Le haut d'une planche : deux bandes de trois vues 6x6.*

## Dans l'interface

1. Remplissez **Infos** (<kbd>Ctrl</kbd>+<kbd>4</kbd>) :
   numéro, film, appareil, développement… C'est imprimé en haut de la
   planche, et la note d'une vue sous la vue.
2. À l'étape **Exporter**, cochez **Planche contact (PDF)**. **Libellés**,
   dessous, est la langue imprimée sur la planche : d'abord celle de l'interface, puis celle que vous choisissez.
3. Exportez. La planche est écrite à la racine du dossier du rouleau, pas avec
   les positifs ; un bouton sous celui de l'export l'ouvre.

## En ligne de commande

```sh
plenka convert 2026-014/ --contact 2026-014/planche.pdf
plenka scan-frames --film color --ice -o 2026-014/ --convert --contact-sheet
```

- `--contact planche.pdf` l'écrit dans ce fichier.
- `--contact-sheet` (ou `contact-sheet = true` dans `plenka.toml`, la case
  **Planche contact (PDF)** de l'étape **Exporter**) l'écrit en
  `<numéro>-contact.pdf` dans le dossier du rouleau, `<numéro>` étant le
  numéro du rouleau (sinon le nom du dossier) ; à côté des positifs avec
  `convert -o` seul.

## Ce qu'elle porte

- **Les vues comme sur le film** : une rangée par bande, sans rotation, à
  la taille réelle quand elles tiennent (sinon réduites à une page).
  Chaque vue est recadrée sur son image et
  entourée d'un bord noir régulier.
- **Les bandes** : `scan-frames` enregistre où chaque vue se trouve dans le
  porte-film, si bien que les rangées suivent les vraies bandes, même
  quand un rouleau est numérisé en plusieurs lots. Les scans plus anciens
  ont des rangées de 6 (24x36), 12 (demi-format), 4 (645) ou 3 (6x6 à
  6x9) vues ; `--contact-row N` le fixe.
- **Le sens** : `--contact-turn auto|0|180` dessine les bandes comme
  numérisées (vue 1 à gauche) ou retournées (vue 1 à droite). `auto` les
  retourne quand la plupart des vues sont plus claires en bas qu'en haut.
- **La page** : A4, `--contact-orientation auto|portrait|landscape`
  (portrait ou paysage) ; `auto` prend le sens où les vues sont dessinées
  plus grandes.
- **Les informations du rouleau** venant de [roll.toml](roll-information.md),
  et la note et les détails de chaque vue sous elle.
- **En bas** : date de numérisation, scanner, résolution, échelle, version
  de plenka et la commande.
