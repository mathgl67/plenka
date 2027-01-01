# Dépannage

## Le scanner

### Le scanner ne répond pas

Une numérisation coupée net (deux fois <kbd>Ctrl</kbd>+<kbd>C</kbd>, un
plantage), ou un autre programme (VueScan, Epson Scan), peut laisser le scanner au milieu d'un
transfert. plenka annule le transfert en attente quand il ouvre le
scanner, et réinitialise le port USB si cela ne suffit pas.

- Si un autre programme tient encore le scanner, fermez-le d'abord : un
  seul programme à la fois peut s'en servir, plenka compris, et une
  seule numérisation à la fois.
- Si rien n'y fait, éteignez et rallumez le scanner.
- **Perfection V600** : une numérisation coupée net laisse ses chariots hors
  de leur place. plenka demande alors d'éteindre et de rallumer le scanner.

Pour arrêter une numérisation en ligne de commande, appuyez une fois sur
<kbd>Ctrl</kbd>+<kbd>C</kbd> et attendez : plenka s'arrête dès que le scanner le
peut, et ramène ses chariots. Cela peut prendre un moment pendant l'étalonnage.
Un second <kbd>Ctrl</kbd>+<kbd>C</kbd> quitte aussitôt.

### macOS : « could not open interface for exclusive access »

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

### Le scanner n'apparaît pas

- **Linux** : la règle udev manque, ou le scanner n'a pas été rebranché
  après son installation. Voir [Installer](install.md#linux).
- **Windows** : le scanner est encore sur le pilote d'Epson. `plenka list`
  montre le pilote ; installez WinUSB avec Zadig, voir
  [Installer](install.md#windows). S'il est déjà sur WinUSB et ne
  s'ouvre pas, un autre programme s'en sert sans doute.
- Vérifiez le câble et que le scanner est allumé : `plenka list` montre
  chaque scanner branché que plenka connaît, et tout autre appareil Epson.
- `unknown` après l'identifiant : plenka ne connaît pas encore ce
  modèle. Voir [Faire prendre en charge votre scanner](new-scanner.md).

### Le nettoyage infrarouge est refusé

- **Film N&B** : l'argent de l'image bloque l'infrarouge. Utilisez
  **Poussières** (`--dust`), ou voyez [Les films sans
  argent](black-and-white.md#les-films-sans-argent) pour l'Ilford XP2 et ses
  semblables.
- **Film sur la vitre** : l'infrarouge du scanner ne fonctionne que dans la
  zone des porte-films.
- **Scanner sans infrarouge** (voir [la liste](scanners.md)) : la case est
  grisée dans l'interface, et `--ice` est refusé. Utilisez
  [**Poussières**](dust.md#couleur-sans-infrarouge--les-petits-points).

## Les vues

### Des vues sont manquées ou mal coupées

- Donnez le format du film (**Format**, `--frame-size`) : les vues qui se
  touchent sont séparées et les vues vides gardées.
- Dans l'interface, déplacez, redimensionnez ou dessinez les vues sur
  l'aperçu avant de numériser.
- Après la numérisation, la vue **Négatif** montre où est tombé le
  recadrage ; l'[outil Recadrage](crop.md#recadrer-à-des-proportions)
  (<kbd>C</kbd>) règle l'image à la main.

### Les vues sont dans le mauvais ordre

Le film a été chargé dans l'autre sens, ou émulsion vers le haut : la dernière
vue arrive en premier. [**Renuméroter…**](light-table.md#renuméroter-les-vues)
leur donne les numéros du négatif ; **Miroir** remet à l'endroit les images
qui se lisent à l'envers.

### Beaucoup de vues sont poussiéreuses

Nettoyez les bandes (soufflette, brosse antistatique), nettoyez le
porte-film (ceux d'Epson ramassent la poussière), et numérisez à nouveau
les vues poussiéreuses : `scan-frames` affiche la commande pour chacune.

### Une vue est marquée « floue ? »

Elle a moins de détails fins que les autres vues du rouleau. Un ciel ou un
mur uni aussi : regardez-la à 100 %. Si elle est vraiment floue, le film
était peut-être courbé dans le porte-film : aplatissez-le, et numérisez la
vue à nouveau.

## Les positifs

### Trop sombre, ou trop clair

Le rouleau entier : bougez **Exposition**. Une vue parmi les autres :
donnez-lui la sienne ([Régler l'exposition](tone.md)). Une scène sombre
reste sombre exprès : voir [Pourquoi une vue reste
sombre](conversion.md#pourquoi-une-vue-reste-sombre).

Si toutes les vues sont fausses, vérifiez **Film** dans les réglages : une
diapositive convertie en négatif sort inversée.

### Une dominante de couleur

Servez-vous des [variantes](color.md#une-dominante--lanneau), ou prenez avec
la pipette quelque chose qui devrait être blanc. Si le rouleau mêle des
films différents, cochez **Chaque vue seule** (groupe **Film**, **Plus…**) : ils n'ont pas
la même base.

### Des taches blanches que l'infrarouge laisse

L'émulsion est écaillée à cet endroit : voir [ce que voit le nettoyage
infrarouge](infrared.md#ce-qui-ne-lest-pas).

### Les couleurs sont pâles dans un autre logiciel

Le fichier est peut-être en Adobe RGB ou en ProPhoto, et le logiciel ignore
son profil. Exportez en sRGB pour le web et les visionneuses simples.

### Le DNG paraît trop sombre

Son exposition est notée à côté de l'image, et certains outils l'ignorent :
voir [DNG](output-formats.md#dng).
