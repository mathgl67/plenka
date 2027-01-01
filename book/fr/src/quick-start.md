# Votre premier rouleau

Des bandes aux fichiers, avec l'interface. Pour le faire dans un terminal,
voir [le même en ligne de commande](first-roll-cli.md).

## 1. Charger le film

Mettez les bandes dans le porte-film, l'[émulsion vers
le bas](importing.md#quel-côté-du-film), et le porte-film sur la vitre. Allumez
le scanner, et fermez tout ce qui pourrait s'en servir (VueScan, Epson
Scan).

## 2. Choisir le dossier du rouleau

Lancez `plenka-gui` : sans dossier, il s'ouvre sur **Numériser**.
Cliquez sur **Nouveau rouleau…**, au milieu, et donnez au rouleau un nom,
`2026-014` par exemple, et le dossier où le mettre, gardé pour le suivant. Un
rouleau est un dossier : ses scans, ses réglages et ses positifs y vont tous.

Des scans déjà faits ? **Ouvrir un dossier de scans…**, ou déposez le dossier
sur la fenêtre. Des JPEG d'un labo, ou les fichiers d'un autre logiciel ?
[Importez-les](importing.md).

## 3. Faire l'aperçu

![L'écran Numériser après un aperçu](images/scan.webp)
*Un porte-film de négatifs noir et blanc 6x6 : trois vues trouvées.*

1. Réglez **Film** (Négatif couleur, Négatif N&B ou Diapositive),
   **Format** (`135`, `6x7`… ou `auto`) et **Résolution**. Pour un film
   couleur, laissez **Nettoyage infrarouge** coché ; la case est grisée quand le scanner
   [n'a pas d'infrarouge](scanners.md).
2. Cliquez sur **Aperçu**. Le porte-film est numérisé rapidement, et les
   vues trouvées y sont dessinées, numérotées.
3. Vérifiez-les. Une vue est mal placée ? Faites glisser ses bords, ou dessinez
   celle qui a été manquée.

## 4. Numériser

Cliquez sur **Numériser N vues**. Le rouleau s'ouvre sur la
planche, et chaque vue y apparaît dès qu'elle est numérisée.

![La planche d'un rouleau](images/light-table.webp)
*La planche : les vues du rouleau, et ses réglages à droite.*

Plus de bandes que le porte-film n'en prend ? Chargez les suivantes et
revenez à **Numériser** : le lot suivant est numéroté à la suite des vues
déjà là.

## 5. Régler

Sans vue sélectionnée, ce que vous changez à droite s'applique au **rouleau entier**. Commencez
par **Exposition** et **Contraste**. Quand une vue demande autre chose,
double-cliquez dessus : elle s'ouvre en grand, et les réglages sont alors les
siens.

![La vue d'une image](images/frame.webp)
*Une vue en grand : ce que vous changez ici ne vaut que pour elle.*

Il n'y a rien à enregistrer : les réglages sont écrits au fur et à mesure,
et les scans ne sont jamais modifiés.

## 6. Exporter

Cliquez sur **Exporter** dans la colonne de gauche, puis sur le bouton en bas
du panneau. Les fichiers vont dans `2026-014/tiff/` : des TIFF 16 bits en
pleine taille. Pour des JPEG, cochez-y d'abord `jpeg`.

## Et ensuite

- Il reste des poussières ? [Retirer poussières et rayures](dust.md).
- Une dominante, des couleurs ternes ? [Régler la couleur](color.md).
- Un horizon qui penche ? [Recadrer, redresser et tourner](crop.md).
- Une page à imprimer et à ranger avec les négatifs ? [Faire une planche
  contact](contact-sheet.md).

Les scans gardent tout : rouvrez le dossier quand vous voulez, changez les
réglages, et exportez à nouveau.
