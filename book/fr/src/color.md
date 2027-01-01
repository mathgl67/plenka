# Régler la couleur

## Une dominante : les variantes {#une-dominante--lanneau}

**Variantes** (<kbd>G</kbd>) montre la vue au milieu, entourée de six
variantes : plus rouge, plus jaune, plus vert, plus cyan, plus bleu, plus
magenta. Cliquez sur celle qui convient : sa couleur devient celle de la vue,
et les variantes recommencent autour d'elle. Cliquez jusqu'à ce que le milieu
soit juste.

![Les variantes](images/ring.webp)
*Les variantes : la vue au milieu, marquée **Actuelle** (sa balance dans sa bulle d'aide).*

- **Couleur**, **Ton** et **pas** sont sur une seconde ligne sous la
  barre. **pas** choisit de combien un clic déplace la couleur : 0,05, 0,1 ou
  0,2 diaph.
- Chaque pas garde la luminosité : ce qu'un canal gagne, les autres le
  perdent. Deux clics opposés (plus bleu, puis plus jaune) s'annulent.
- Un clic règle la **Balance** de cette vue seule. Pour celle de tout le rouleau,
  réglez **Balance** sur la [planche](light-table.md).

En ligne de commande, le même réglage est `--balance`, en diaphs pour le
rouge, le vert et le bleu : `--balance 0,-0.15,0` retire une dominante
verte, `--balance 0.1,0,-0.1` réchauffe.

## Quelque chose qui devrait être gris

Cliquez sur la pipette près de **Balance** (ou <kbd>I</kbd> : sur un négatif, la
troisième, après le noir et le blanc ; sur une diapositive, la seule), puis sur ce
qui doit être gris dans l'image : une route, une pierre, un nuage, une charte
grise. La balance qui le rend gris est réglée, sa luminosité gardée, pour tout le
rouleau quand la pipette est prise sur la [planche](light-table.md) sans vue sélectionnée, ou pour la
vue quand elle l'est dans les réglages de la vue. Ni les ombres les plus profondes ni une couleur vive ne
conviennent : plenka le dit et ne change rien.

Une chose grise peut être colorée par sa lumière : la neige à l'ombre est bleue,
un mur le soir orangé. Rendue grise, elle perd cette lumière ; revenez un
peu en arrière avec les variantes.

Sur un négatif qui contient un mur blanc ou une ombre profonde, prenez-les avec
l'autre
[pipette](tone.md#points-noir-et-blanc--la-pipette) : le point devient blanc
ou noir, et neutre aussi.

## Une dominante dans les ombres ou les hautes lumières seulement

Des ombres vertes sous des hautes lumières justes, un ciel violet au-dessus d'un
sol neutre : les couches du film ne se sont pas suivies, et une seule balance
pour toute l'image ne fait que déplacer la dominante. Réglez d'abord
**Balance**, sur les tons moyens, puis **Balance des ombres** ou **Balance des
lumières** (dans **Couleur**) : les trois curseurs de chacune n'agissent que là, en diaphs, et le
gris moyen ne bouge pas. Pour retirer une dominante verte, baissez G (le
vert) ; une violette, montez-le.

En ligne de commande : `--balance-shadows 0,-0.2,0`,
`--balance-highlights 0,0.1,0`.

## Des couleurs plus vives

- **Vibrance** ne relève que les couleurs ternes : le feuillage et la peau y
  gagnent, les couleurs vives restent telles quelles. Commencez par elle.
- **Saturation** les relève toutes.
- **Garder la teinte** empêche les couleurs claires de virer en approchant
  du blanc : un coucher de soleil orange reste orange au lieu de jaunir.

## Un film délavé

Les colorants des vieux films couleur pâlissent, chacun à son rythme, et un
voile monte : les vieilles Ektachrome virent au rouge ou au magenta, les vieux
négatifs perdent le contraste d'une couche.

**Couleurs délavées** (`--restore`) les ramène : `1` va jusqu'au bout, `0` (par
défaut) laisse le rendu tel qu'il était.

- Les densités de chaque couche reviennent sur celles de la couche la moins
  délavée (le vert sur un négatif). Les parties denses, qui ont perdu
  davantage, reviennent de plus loin.
- La mesure se fait sur les pixels presque gris de tout le rouleau : les sujets
  très colorés ne votent pas.
- Un négatif retrouve aussi le contraste perdu, et les couleurs sont ravivées
  d'autant que le film a pâli.
- Une diapositive est restaurée pour moitié d'après elle-même (elle pâlit selon le
  temps qu'elle a été projetée), pour moitié d'après le rouleau.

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
