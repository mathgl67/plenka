# Régler la netteté et le grain

Jugez les deux à 100 % (<kbd>1</kbd> dans la vue d'une image) : réduite à la
taille de l'écran, une vue les cache.

## La netteté

- **Netteté** agit par défaut, à 0,5 : elle rend les contours plus francs, et
  épargne le grain le plus fin. Son rayon est mesuré sur le film : un même
  réglage a le même aspect à toute résolution.
- **Déflouter** va plus loin : il défait le flou du scanner lui-même, sur le
  scan, avant la conversion. Essayez 5 à 10 µm. C'est plus lent, et sans
  halo.

Une vue marquée **floue ?** sur la table lumineuse a moins de détails que les
autres du rouleau. La netteté ne ramène pas ce que l'objectif a manqué ;
mais si le film était courbé dans le porte-film, numérisez la vue à
nouveau.

## Le grain

- **Grain** l'adoucit, et garde les contours de l'image. Il est mesuré sur
  chaque vue, dans les ombres, les tons moyens et les hautes lumières : 0,5
  adoucit, 1 commence à paraître lisse.
- **Bruit couleur** ne retire que les points colorés du film couleur. Il agit
  par défaut.

```sh
plenka convert 2026-014/ --deblur 7 --sharpen 0.4 --grain 0.3
```

Les autres réglages sont dans [Netteté et
grain](converting.md#netteté-et-grain).
