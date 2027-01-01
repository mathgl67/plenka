# Protéger les scans bruts

Avec les années, un disque peut perdre quelques octets sans rien dire, et un
seul suffit à abîmer une bande d'un scan. plenka écrit une *parité* à côté des
scans bruts d'un rouleau : des données en plus, à partir desquelles les parties
abîmées peuvent être refaites, à l'identique.

Elle ne remplace pas une sauvegarde : la parité est perdue avec le disque où
elle se trouve. Copiez le rouleau avec ses fichiers de parité, et chaque copie
pourra être vérifiée et réparée seule.

Dans l'interface, tout se fait dans une fenêtre : **Protéger les scans…**, dans le
menu du rouleau en haut à gauche, qui dit aussi où en est la protection.

## Protéger un rouleau

**Protéger** : la taille de la parité, et les vues perdues qu'elle suffit à
refaire, sont écrites au-dessus du bouton. Vous pouvez fermer la fenêtre entre-temps : la barre montre
l'avancement.

Quand des scans sont ensuite ajoutés, renumérotés ou supprimés, **Protection à
refaire** apparaît dans la barre (dans une fenêtre étroite, seulement dans
le menu du rouleau).

En ligne de commande :

```sh
plenka protect 2026-014/
```

écrit deux fichiers dans le dossier du rouleau, pour les scans, leurs passes
infrarouges et les raws d'appareil photo gardés avec eux (`NN-raw.dng`) :

- `scans.par2`, les sommes de contrôle ;
- `scans.vol000+202.par2`, la parité (202 : son nombre de blocs).

`plenka.toml`, `roll.toml` et les positifs ne sont pas protégés : les deux
premiers changent, les autres peuvent être exportés à nouveau.

La parité fait 10 % de la taille des scans, et toujours assez pour refaire la plus
grosse vue, avec sa passe infrarouge : 25 % pour un rouleau de 4 vues. Sur un
rouleau de nombreuses vues, **Une vue entière** écrit des fichiers plus petits,
juste assez pour une vue (environ 3 % pour 36 vues). En ligne de commande :

```sh
plenka protect 2026-014/ --parity frame   # ou un pourcentage : --parity 20
```

Protégez à nouveau le rouleau après avoir numérisé d'autres vues, ou les avoir
[renumérotées](light-table.md#renuméroter-les-vues) : toute la parité est alors
recalculée.

## Vérifier un rouleau

**Vérifier**, ou

```sh
plenka verify 2026-014/
```

lit tous les scans, n'en change aucun, et nomme ceux qui sont abîmés, absents, ou
pas encore protégés. La fenêtre dit ensuite quand ils ont été trouvés intacts la
dernière fois (gardé dans le dossier du rouleau, dans `.plenka/intact.toml`) :
vérifiez une archive une ou deux fois par an, et après l'avoir copiée. Les vues renumérotées depuis sont reconnues à leur
contenu. La commande échoue (code de sortie 1) quand quelque chose n'est plus
comme avant, pour qu'un script le sache.

## Réparer un rouleau

**Réparer**, qui apparaît quand une vérification trouve des dégâts que la parité
peut refaire, ou

```sh
plenka repair 2026-014/
```

refait les scans abîmés ou absents, exactement comme ils étaient, sous les
numéros de vues d'aujourd'hui. Chacun est vérifié en entier avant de prendre sa
place, et le fichier abîmé est gardé à côté (`01.tiff.damaged`) : supprimez-le
quand tout va bien. Quand trop de données sont perdues pour la parité présente,
rien n'est changé.

Un scan que vous avez remplacé vous-même depuis la protection du rouleau est,
pour la parité, un scan abîmé : l'ancien est refait, et le vôtre gardé sous le nom
`01.tiff.damaged`. Rendez-lui ensuite son nom, puis
[acceptez-le](#un-scan-que-vous-avez-changé-vous-même).

Un disque qui abîme des fichiers recommencera : copiez le rouleau sur un autre.

Les fichiers sont au format PAR2 : tout programme qui le lit répare le rouleau,
sans plenka. Avec [par2cmdline](https://github.com/Parchive/par2cmdline), dans
le dossier du rouleau :

```sh
par2 repair scans.par2
```

Il rend leurs anciens noms aux vues renumérotées depuis leur protection :
utilisez-le alors sur une copie du dossier.

## Un scan que vous avez changé vous-même

Avant d'écrire une nouvelle parité, plenka vérifie les scans avec celle qui est
là, et refuse quand l'un d'eux a changé : le dégât serait protégé lui aussi. Pour
des vues que vous avez numérisées à nouveau ou supprimées, **Je les ai changés
moi-même…** les protège telles quelles ; en ligne de commande, donnez leurs
numéros :

```sh
plenka protect 2026-014/ --accept 7
```
