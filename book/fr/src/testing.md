# Tester votre scanner

plenka connaît plus de scanners que son auteur n'en possède. Si le vôtre
est dans le tableau ci-dessous, un essai d'une demi-heure environ dit s'il
fonctionne, ou ce qui manque. Aucune connaissance particulière n'est
nécessaire : vous numérisez une bande de film, puis vous renvoyez un ou
deux fichiers.

> [!WARNING]
> Restez près du scanner pendant l'essai. S'il fait un bruit qu'il ne fait
> pas d'habitude, éteignez-le, et dites-le dans votre réponse.

## Ce qui est attendu pour votre scanner

| Votre scanner | Quoi tester |
|---|---|
| **Perfection 1650**, **1650 Photo** | Les étapes 1 à 6, avec une bande de film 35 mm ou des diapositives, à **1600** dpi. Dites si la lampe pour le film est dans le couvercle (le modèle Photo) ou achetée à part |
| **Perfection 1640SU**, **1660**, **2400**, **2450**, **3200 Photo**, **Expression 1600** | Les étapes 1 à 6. Si plenka refuse le scanner à l'aperçu, c'est aussi une réponse : passez directement à l'étape 5, le rapport dit ce qu'il nous faut |
| **Perfection 4870**, **4990 Photo**, **GT-X970** | Les étapes 1 à 6 avec un négatif couleur, **Nettoyage infrarouge** coché. Sur le 4990, si vous le pouvez, une seconde fois avec **Film sur** réglé sur **Vitre** |
| **Expression 1680**, **10000XL**, **11000XL**, **12000XL** | Les étapes 1 à 6, avec l'unité de transparence (la lampe pour le film) montée |
| **Plustek OpticFilm 135**, **135i**, **8200i**, **8300i** | Les étapes 1 à 6, après avoir lu [ce qu'ils ont de particulier](scanners.md#les-scanners-opticfilm-de-plustek). **Nettoyage infrarouge** coché sur les autres que le 135 ; le 135 n'en a pas |
| **Canon CanoScan FS4000US** | Des diapositives, montées ou en bande : seuls des négatifs ont été essayés, en couleur et en noir et blanc |
| **Perfection V600** | Rien d'indispensable : il fonctionne. Une vraie diapositive, ou une vue à 1600 ou 6400 dpi, reste la bienvenue |
| **Perfection V700**, **V750**, **V800**, **V850** | Rien : ils sont testés |

Votre scanner n'est pas dans le tableau ? Voir [Faire prendre en charge
votre scanner](new-scanner.md).

## 1. Installer plenka

1. Prenez la [version
   nightly](https://github.com/mathgl67/plenka/releases/tag/nightly) : la
   plus récente, qui connaît ces scanners.
2. Suivez [Installer](install.md#donner-le-scanner-à-plenka) pour votre
   système, afin que plenka puisse utiliser le scanner. Sous Windows, le
   programme d'Epson ne voit ensuite plus le scanner ; la même page dit
   comment revenir en arrière.

## 2. Se préparer

1. Quittez Epson Scan, VueScan et tout autre programme de numérisation.
2. Retirez du couvercle le fond blanc pour documents, si le vôtre en a un :
   il cache la lampe pour le film.
3. Mettez une bande de film dans le porte-film, le porte-film sur la vitre,
   et fermez le couvercle. Prenez des images que vous voulez bien montrer.
4. Allumez le scanner et attendez que son voyant ne clignote plus.

## 3. L'aperçu

1. Lancez plenka (`plenka-gui`). Il s'ouvre sur **Numériser**.
2. Cliquez sur **Nouveau rouleau…**, au milieu : nommez-le `essai-scanner` et
   mettez-le sur votre bureau, par exemple.
3. Choisissez votre **Film**. Laissez **Format** sur `auto`.
4. Cliquez sur **Aperçu**.

![L'écran Numériser après un aperçu](images/scan.webp)
*Après l'aperçu : le film dans son porte-film, et un cadre numéroté sur
chaque vue.*

**Vous devez voir** votre film, avec un cadre sur chaque vue. Si le film
est là mais qu'un cadre manque ou tombe mal, dessinez-le à la souris et
continuez. Si un message en rouge apparaît à la place, ou rien au bout de
trois minutes, passez à l'étape 5.

## 4. Numériser une vue

1. Ne gardez qu'un cadre : cliquez sur chacun des autres et appuyez sur
   <kbd>Suppr</kbd>.
2. Réglez **Résolution** sur **1600**.
3. Décochez **Nettoyage infrarouge**, sauf si le tableau ci-dessus le demande
   coché. Sur un scanner sans infrarouge, la case est déjà grisée.
4. Cliquez sur **Numériser 1 vue**, et attendez : quelques minutes.

**Vous devez voir** votre photo, en positif, sur la planche.
Est-elle nette, entière, avec des couleurs plausibles ? Elles n'ont pas
besoin d'être parfaites.

## 5. Enregistrer le rapport

Faites-le maintenant, avant de fermer plenka, que tout se soit bien passé
ou non.

1. En bas de la colonne de gauche, cliquez sur **?**, puis sur **Rapport
   pour le support…**.
2. Enregistrez le fichier `plenka-report.txt` dans votre dossier d'essai.
3. Attendez le message **Rapport enregistré**. Avec un scanner qui ne
   répond plus, cela peut prendre quelques minutes.

![Le menu ?](images/help-menu.webp)
*Rapport pour le support, dans le menu ?.*

Le rapport contient la version de plenka, votre système, ce que le scanner
a répondu et les erreurs. Il ne contient aucune image, et rien n'est envoyé
tout seul. Il nomme les dossiers que vous avez ouverts : relisez-le avant
de l'envoyer, c'est un simple texte.

## 6. L'envoyer

Envoyez à la personne qui vous a donné cette page, par e-mail ou comme vous
vous écrivez d'habitude :

- **`plenka-report.txt`** ;
- de votre dossier d'essai, **`preview.tiff`** et **`01.tiff`**, s'ils y
  sont (et `01-ir.tiff`, avec le nettoyage infrarouge). Ils sont gros :
  passez par un service de partage de fichiers (WeTransfer, Google
  Drive…) ;
- vos réponses à ces questions :
  1. Quel est le scanner, exactement comme c'est écrit dessus ?
  2. Quel film avez-vous numérisé ?
  3. A-t-il fait un bruit inhabituel, ou s'est-il arrêté ?
  4. L'image est-elle correcte ? Sinon, qu'est-ce qui ne va pas ?

Personne ne vous a donné cette page ? [Ouvrez plutôt un
ticket](https://github.com/mathgl67/plenka/issues/new?template=test-report.md).
Les tickets sont publics : joignez le rapport, mais pas une photo que vous
voulez garder pour vous.

Merci : c'est votre essai qui permet de déclarer que ce scanner fonctionne,
pour tous ceux qui en ont un.
