# Travailler des diapositives

Réglez **Film** sur Diapositive avant de numériser, ou donnez
`--film slide`. Avec le nettoyage infrarouge :

```sh
plenka scan-frames --film slide --ice -o diapos/
plenka convert diapos/
```

## Ce qui change

`--film slide` (noté `film = "slide"` dans `plenka.toml` quand le rouleau
est numérisé en diapositives, et **Film** dans les réglages de l'interface)
n'inverse pas : les couleurs et le contraste de la diapositive sont gardés,
et une seule exposition est réglée pour tout le rouleau. Le ton local est
alors désactivé et l'épaule des hautes lumières à 0.85, sauf si vous les
réglez ; la base et le gamma du film, les tons moyens neutres et les
options d'écrêtage ne font rien.

Numérisez-les aussi en diapositives : numérisées en négatif couleur, leurs
ciels sont surexposés et leurs couleurs fausses.

> [!NOTE]
> Des diapositives ont été numérisées ainsi sur un V700, mais leurs
> couleurs n'ont pas encore été comparées à une diapositive sur une table
> lumineuse. Le nettoyage infrarouge peut prendre les traces d'argent de
> la Kodachrome pour des poussières : `--no-ice` dans ce cas.

## Des diapositives devenues rouges

Les vieilles diapositives pâlissent : voir [Un film
délavé](color.md#un-film-délavé).
