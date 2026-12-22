# Régler la couleur

## Une dominante : l'anneau

**Anneau** (<kbd>G</kbd>) montre la vue au milieu, entourée de six
variantes : plus rouge, plus jaune, plus vert, plus cyan, plus bleu, plus
magenta. Cliquez celle qui convient : sa couleur devient celle de la vue,
et l'anneau recommence autour d'elle. Cliquez jusqu'à ce que le milieu
soit juste.

![L'anneau](images/ring.webp)
*L'anneau : la vue au milieu, marquée **Actuelle** (sa balance dans sa bulle d'aide).*

- **Couleur**, **Ton** et **pas** sont sur une seconde ligne sous la
  barre. **pas** choisit de combien un clic déplace la couleur : 0,05, 0,1 ou
  0,2 diaph.
- Chaque pas garde la luminosité : ce qu'un canal gagne, les autres le
  perdent. Deux clics opposés (plus bleu, puis plus jaune) s'annulent.
- Un clic règle **Balance** : celle du rouleau entier, ou celle de la vue
  quand **Vue N** est choisi dans les réglages ou que la vue a sa propre
  balance.

En ligne de commande, le même réglage est `--balance`, en diaphs pour le
rouge, le vert et le bleu : `--balance 0,-0.15,0` retire une dominante
verte, `--balance 0.1,0,-0.1` réchauffe.

## Quelque chose qui devrait être gris

Si l'image contient un mur blanc ou une ombre profonde, prenez-la avec la
[pipette](tone.md#points-noir-et-blanc--la-pipette) : le point devient blanc
ou noir, et neutre aussi.

## Des couleurs plus vives

- **Vibrance** ne relève que les couleurs ternes : le feuillage et la peau y
  gagnent, les couleurs vives restent telles quelles. Commencez par elle.
- **Saturation** les relève toutes.
- **Garder la teinte** empêche les couleurs claires de virer en approchant
  du blanc : un coucher de soleil orange reste orange au lieu de jaunir.

## Un film délavé

Les colorants des vieux films couleur pâlissent, chacun à son rythme et
pas en proportion (les parties denses perdent davantage), et un voile
monte : les vieilles Ektachrome virent au rouge ou au magenta, les vieux
négatifs perdent le contraste d'une couche. `--restore 0..1` (**Restaurer
les couleurs délavées** dans l'interface) ramène les densités de chaque
couche sur celles de la couche la moins délavée (le vert sur un négatif),
mesurées sur les pixels presque gris de tout le rouleau : les sujets très
colorés ne votent pas. Un négatif délavé retrouve aussi le contraste
perdu, et les couleurs sont ravivées d'autant que le film a pâli. Chaque
diapositive est restaurée pour moitié seule (une diapositive pâlit selon
le temps qu'elle a été projetée), pour moitié comme le rouleau. `1` va
jusqu'au bout, `0` (par défaut) laisse le rendu tel qu'il était.

Sur un film qui n'a pas pâli, elle agit comme un fort équilibre du gris
sur le rouleau : un rouleau qui mêle intérieurs chauds et plein jour sort
plus froid au jour. Gardez-la pour les films délavés.

> [!NOTE]
> Essayée sur des films délavés synthétiques et sur des diapositives
> numérisées avec une dominante, pas encore sur un rouleau vraiment
> délavé : une numérisation d'un tel rouleau est bienvenue.

## Des couleurs à retoucher

Pour continuer dans un logiciel de photo, exportez en Adobe RGB ou ProPhoto
avec [une recette à vous](exporting.md#recettes) : ils gardent des couleurs
saturées que le sRGB écrête. Voir [Espaces
couleur](output-formats.md#espaces-couleur).
