# Dépannage

## Le scanner ne répond pas

Une numérisation interrompue par <kbd>Ctrl</kbd>+<kbd>C</kbd>, ou un autre
programme (VueScan, Epson Scan), peut laisser le scanner au milieu d'un
transfert. plenka annule le transfert en attente quand il ouvre le
scanner, et réinitialise le port USB si cela ne suffit pas.

- Si un autre programme tient encore le scanner, fermez-le d'abord : un
  seul programme à la fois peut s'en servir, plenka compris : une
  numérisation à la fois.
- Si rien n'y fait, éteignez et rallumez le scanner.
- **Perfection V600** : une numérisation interrompue par
  <kbd>Ctrl</kbd>+<kbd>C</kbd> laisse ses chariots hors de leur place.
  plenka demande alors d'éteindre et de rallumer le scanner.

## macOS : « could not open interface for exclusive access »

L'erreur finit par `(error 0xe00002c5)` : un autre programme du Mac a le
scanner ouvert, et macOS ne laisse qu'un programme à la fois s'en servir.
Ce n'est pas une question de permissions.

1. Fermez les programmes qui peuvent le tenir :
   - **Epson Event Manager**, qu'installe Epson Scan 2. Il tourne en tâche
     de fond, pour les boutons du scanner, et démarre avec la session :
     quittez-le, et retirez-le de Réglages Système → Général → Ouverture.
   - **Epson Scan 2**, **VueScan**, un autre **plenka** (la ligne de
     commande et l'interface en même temps).
   - **Transfert d'images**, **Aperçu** et **Photos**, qui ouvrent le
     scanner par le pilote d'Epson. Dans Transfert d'images, choisissez le
     scanner et réglez ce qu'ouvre son branchement sur **Aucune
     application**.
2. Débranchez le scanner, rebranchez-le, et essayez à nouveau.

Pour voir lesquels tournent, dans le Terminal :

```sh
ps aux | grep -i -E 'epson|vuescan|plenka|image ?capture' | grep -v grep
```

## Le scanner n'apparaît pas

- **Linux** : la règle udev manque, ou le scanner n'a pas été rebranché
  après son installation. Voir [Installation](install.md#linux).
- **Windows** : le scanner est encore sur le pilote d'Epson. `plenka list`
  montre le pilote ; installez WinUSB avec Zadig, voir
  [Installation](install.md#windows). S'il est déjà sur WinUSB et ne
  s'ouvre pas, un autre programme s'en sert sans doute.
- Vérifiez le câble et que le scanner est allumé : `plenka list` montre
  chaque appareil Epson branché.
- `unknown` après l'identifiant : plenka ne connaît pas encore ce
  modèle. Voir [Faire prendre en charge votre scanner](new-scanner.md).

## Le nettoyage infrarouge est refusé

Le film N&B argentique bloque l'infrarouge : le Digital ICE ne peut pas y
voir les poussières, et `--ice` est refusé en N&B avant même de toucher au
scanner. Utilisez plutôt **Poussières** (`--dust`). Les films N&B
chromogènes (Ilford XP2 et semblables) n'ont pas d'argent : numérisez-les
comme négatifs couleur avec nettoyage infrarouge, et baissez la
**Saturation** à -1 pour un positif gris.

Il n'y a pas non plus de passe infrarouge pour le film sur la vitre :
l'infrarouge du scanner ne fonctionne que dans la zone des porte-films.

## Des vues sont manquées ou mal coupées

- Donnez le format du film (**Format**, `--frame-size`) : les vues qui se
  touchent sont séparées et les vues vides gardées.
- Dans l'interface, déplacez, redimensionnez ou dessinez les vues sur
  l'aperçu avant de numériser.
- Après la numérisation, la vue **Négatif** montre où est tombé le
  recadrage ; faites glisser le contour pour régler l'image à la main.

## Beaucoup de vues sont poussiéreuses

Nettoyez les bandes (soufflette, brosse antistatique), nettoyez le
porte-film (ceux d'Epson ramassent la poussière), et numérisez à nouveau
les vues poussiéreuses : `scan-frames` affiche la commande pour chacune.
