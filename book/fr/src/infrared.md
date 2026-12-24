# Ce que voit le nettoyage infrarouge

Les colorants d'un film couleur laissent passer l'infrarouge ; la poussière
et les rayures l'arrêtent ou le dispersent. Une seconde passe en infrarouge
montre donc les défauts sans l'image. Epson l'appelle Digital ICE.

![Le scan, sa passe infrarouge, et la vue réparée](images/infrared.webp)
*Un détail de ciel, très agrandi. À gauche : la vue sans nettoyage. Au milieu : sa passe infrarouge. À droite : réparée, sauf un éclat dans l'émulsion.*

## Ce qui est réparé

- Les poussières, les poils et les rayures : la partie opaque est comblée
  d'après ce qui l'entoure, avec le grain de l'image elle-même.
- Les défauts pâles, à travers lesquels l'image se voit encore : ils sont
  éclaircis plutôt que comblés, pour garder le détail qu'ils couvrent.

## Ce qui ne l'est pas

- **L'émulsion manquante.** Dans l'image ci-dessus, un éclat de la couche du
  film est parti. L'infrarouge le traverse comme le reste : seul son bord se
  voit. plenka ne peut pas savoir qu'il y a là quelque chose à combler.
  Recadrez pour l'écarter, ou [retouchez-le](retouch.md).
- **Les défauts plus larges que la limite** (0,4 mm par défaut), pour que de
  grandes formes sombres ne soient pas prises pour de la poussière : voir
  [les réglages](dust.md#film-couleur-et-diapositives--linfrarouge).
- **Les marques sur un film argentique noir et blanc.** Son argent arrête
  l'infrarouge comme le fait la poussière : la passe montrerait l'image
  elle-même. Les diapositives Kodachrome, qui gardent des traces d'argent,
  peuvent en souffrir aussi.
- **Le film sur la vitre.** L'infrarouge du scanner ne fonctionne que dans la
  zone des porte-films : là, [`--dust`](dust.md#couleur-sans-infrarouge--les-petits-points)
  retire les petits points.
