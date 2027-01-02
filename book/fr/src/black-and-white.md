# Travailler en noir et blanc

![Trois vues en noir et blanc](images/black-and-white.webp)
*Deux vues 6x7 et une 6x6, converties par plenka.*

## Numériser

Réglez **Film** sur Négatif N&B, ou donnez `--film bw`. Le **Nettoyage
infrarouge** ne s'applique pas : l'argent de l'image bloque l'infrarouge, et
plenka le refuse avant même de toucher au scanner.

```sh
plenka scan-frames --film bw -o 2026-015/
```

## Convertir

Les réglages sont ceux de la couleur, sans ceux des couleurs. Ce qui compte
d'ordinaire :

- **Contraste**, ou une [courbe](tone.md#la-courbe) : le rendu automatique
  est plutôt doux, pour garder tous les tons ;
- **Clarté**, pour la matière ;
- **Grain**, pour [l'adoucir](sharpness.md#le-grain) ;
- **Gamma du film** (groupe **Film**), si le développement a été poussé ou
  retenu : une valeur plus haute pour un développement contrasté, afin que
  le positif soit plus doux.

Pour choisir l'exposition et le contraste à l'œil, ouvrez une vue et appuyez
sur <kbd>G</kbd> : [les variantes](tone.md#à-lœil--lanneau) l'entourent de huit
autres. Habitué du labo ? <kbd>T</kbd>, [Tirage](darkroom.md), va par stops, par
grades et par bandes d'essai.

```sh
plenka convert 2026-015/ --contrast 0.3 --clarity 0.1
```

## Le virage

**Virage** (dans **Ton**, sur les scans noir et blanc) colore le positif comme un tirage
dans un bain de virage. Les tons ne bougent pas ; le noir et le blanc du papier restent
neutres.

| | |
|---|---|
| **sélénium** | un brun froid, un peu pourpre, dans les ombres |
| **sépia** | un brun chaud, plus fort dans les tons clairs |
| **or** | un bleu froid, dans les tons clairs |
| **sélénium et or** | un bain après l'autre : les ombres du sélénium, les tons clairs de l'or (`selenium-gold`) |

Une fois l'un d'eux choisi, deux teintes apparaissent dessous, celle des ombres puis celle
des hautes lumières : la teinte, sa couleur montrée devant, et la force. Les bouger fait le
virage à votre goût : une ombre froide sous une lumière chaude, pour un virage partiel.

Les fichiers sont alors en couleur. Un DNG n'est pas viré.

```sh
plenka convert 2026-015/ --toning sepia
plenka convert 2026-015/ --toning 250:10,70:30
```

## Les poussières

Sans infrarouge, elles se voient davantage. Nettoyez bien le film, puis
essayez [Poussières](dust.md#noir-et-blanc--les-points-de-poussière), et
regardez le résultat à 100 %.

## Les films sans argent

Le film N&B argentique bloque l'infrarouge : le Digital ICE ne peut pas y
voir les poussières, et `--ice` est refusé en N&B avant même de toucher au
scanner. Utilisez plutôt **Poussières** (`--dust`). Les films N&B
chromogènes (Ilford XP2 et semblables) n'ont pas d'argent : numérisez-les
comme négatifs couleur avec nettoyage infrarouge, et baissez la
**Saturation** à -1 pour un positif gris.
