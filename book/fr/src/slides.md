# Travailler des diapositives

Réglez **Film** sur Diapositive avant de numériser, ou donnez
`--film slide`. Avec le nettoyage infrarouge :

```sh
plenka scan-frames --film slide --ice -o 2026-016/
plenka convert 2026-016/
```

## Ce qui change

`--film slide` (noté `film = "slide"` dans `plenka.toml` quand le rouleau
est numérisé en diapositives, et **Film** dans les réglages de l'interface)
n'inverse pas : le contraste de la diapositive est gardé, les couleurs du
scanner sont [corrigées](#les-couleurs-du-scanner), et une seule exposition
est réglée pour tout le rouleau. Le ton local est
alors désactivé et l'épaule des hautes lumières à 0.85, sauf si vous les
réglez ; la base et le gamma du film, les tons moyens neutres et les
options d'écrêtage ne font rien.

Numérisez-les aussi en diapositives : numérisées en négatif couleur, leurs
ciels sont surexposés et leurs couleurs fausses.

> [!NOTE]
> Le nettoyage infrarouge peut prendre les traces d'argent de la
> Kodachrome pour des poussières : `--no-ice` dans ce cas.

## Les couleurs du scanner

Le rouge, le vert et le bleu d'un scanner ne sont pas ceux d'un écran :
montrés tels quels, les ciels bleus et l'herbe sont ternes. **Couleurs des
diapositives** (`--slide-color 0..1`) les corrige, à 1 par défaut en
diapositive ; les gris ne changent pas. `0` donne les couleurs du scanner
telles quelles, comme plenka jusqu'à la version 0.4.0. Les fichiers DNG ont
aussi la correction.

Elle agit sur les scans des Epson V700, V750, V800 et V850, que le fichier
nomme ; sur les autres elle ne fait rien, et `convert` le dit. Elle a été
mesurée avec des Velvia numérisées sur un V700, par rapport aux scans des
mêmes diapositives par VueScan, et non avec une mire de couleurs : servez-vous
de **Saturation** et de **Balance** si un autre film ne va pas. La pipette près
de **Balance** rend gris [ce qui doit
l'être](color.md#quelque-chose-qui-devrait-être-gris).

## Des diapositives devenues rouges

Les vieilles diapositives pâlissent : voir [Un film
délavé](color.md#un-film-délavé).
