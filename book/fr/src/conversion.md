# Du négatif au positif

Inverser les valeurs d'un négatif ne donne pas une photographie. Cette page
dit ce que fait plenka à la place, et quel réglage agit où.

![Un négatif couleur, et son positif](images/negative-positive.webp)
*Le scan, linéaire et encore orange, et le positif.*

## Ce que contient le scan

Un scan est une mesure : combien de lumière traverse le film en chaque
point, sur 16 bits, sans aucune correction. Rien n'est décidé à ce moment,
sauf la résolution et la passe infrarouge. C'est pourquoi un rouleau peut
être converti à nouveau à tout moment, et pourquoi les scans sont les
fichiers à garder.

## Un rouleau, un rendu

Le rouleau entier est analysé ensemble : base du film, balance des couleurs et
contraste, comme des tirages faits au même réglage d'agrandisseur. L'exposition
fait exception : chaque vue fait la moitié du chemin de celle du
rouleau vers la sienne, comme un tireur choisit le temps de pose de chaque
tirage. Les vues d'une même scène se ressemblent alors, et une vue sombre reste
plutôt sombre. `--frame-exposure` règle ce chemin : 0, une seule exposition pour
le rouleau (un panorama, un bracketing) ; 1, toutes les vues aussi claires.
`--per-frame` analyse au contraire chaque vue seule (vues de films différents,
bandes d'essai).

C'est la principale différence avec un programme qui règle chaque image à
part, où deux vues d'une même scène peuvent sortir avec deux ciels.

## Les étapes

1. **Réparation.** Les défauts vus à l'[infrarouge](infrared.md) sont
   comblés, ceux que vous avez [retouchés](retouch.md) couverts. La vue est redressée, puis recadrée sur son image.
2. **Base du film.** Le film clair entre les vues donne la base, et en
   couleur son masque orange. Les densités se comptent à partir de là.
3. **Noir, blanc et balance.** Les densités les plus sombres et les plus
   claires du rouleau donnent les extrémités de l'échelle. Un film couleur a
   trois couches de contraste inégal : chaque canal est ramené à la même
   échelle, et les tons moyens presque gris sont rendus neutres.
4. **Exposition.** Le rouleau est réglé pour que sa moyenne tombe sur le gris
   moyen, un peu moins sur les scènes claires, pour qu'elles gardent leur
   détail ; puis chaque vue fait la moitié du chemin vers la sienne.
5. **Ton local**, **hautes lumières** et **ombres**, **clarté**, **contraste** et **saturation** agissent sur la
   lumière de la scène ; puis le **vignetage** et les
   [masques](masks.md), s'il y en a.
6. **Épaule.** Les hautes lumières vont doucement vers le blanc au lieu
   d'être écrêtées, comme sur le papier photo.
7. **Courbe**, puis espace couleur du fichier.
8. **Grain** et **netteté** ; puis le [virage](black-and-white.md#le-virage) d'un positif noir
   et blanc.

Chacune a son réglage, avec sa valeur par défaut, dans [plenka
convert](converting.md#options). Les valeurs par défaut visent un positif
juste, pas une image finie : neutre, plutôt doux, avec tous ses tons.

## Pourquoi une vue reste sombre

Analysée seule, une vue de nuit sortirait grise. Au milieu du rouleau, elle
reste plus près de ce qu'elle était : une image sombre, seulement deux fois
moins loin des autres. Quand ce n'est pas ce que vous voulez, ouvrez la vue et
bougez son **Exposition**, ou bougez **Égaliser les vues** (`--frame-exposure`)
pour tout le rouleau : 0 laisse sombres les vues sombres, 1 rend toutes les vues
aussi claires. La base du film et les couleurs restent celles du rouleau ; pour
des films qui ne sont pas un seul rouleau, **Chaque vue seule** les analyse une
à une.
