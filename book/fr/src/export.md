# Exporter

**Exporter les positifs** écrit les positifs dans le dossier `positives/`
du rouleau, comme le ferait [`plenka convert`](converting.md), avec les
informations du rouleau écrites dans chacun.

La section **Export** des réglages, sous les autres, règle ce qui est
écrit ; elle est enregistrée dans `plenka.toml` avec les autres réglages.

| Réglage | |
|---|---|
| **Nom** | le nom des positifs, `{number}-{frame}` par défaut : voir [Noms](#noms) |
| **Format** | TIFF, JPEG ou DNG (voir [Formats de sortie](output-formats.md)) |
| **Espace couleur** | sRGB, Adobe RGB ou ProPhoto, pour les positifs couleur |
| **Bits** | 8 ou 16, pour le TIFF |
| **Qualité** | la qualité JPEG |
| **Réduire à** | le positif lui-même réduit à ce grand côté |
| **Copies** | des copies réduites à côté de chaque positif, comme `jpeg:2048, jpeg:800` |
| **Planche contact** | aussi `positives/<rouleau>-contact.pdf`, avec les vues par bande (**Par bande**) et le sens des bandes (**Bandes**) |

La section montre où vont les fichiers. Après un export, le rapport liste
les fichiers et les vues poussiéreuses, et une version des réglages est
gardée dans l'[historique](information.md#historique).

## Noms

Les positifs sont nommés d'après le **Numéro** du rouleau (dans les
[informations](information.md)) et celui de la vue : un rouleau numéroté
`2026-06` donne `2026-06-01.jpg`, `2026-06-02.jpg`… Sans numéro, le nom du
dossier du rouleau le remplace. Le nom peut contenir :

| Champ | |
|---|---|
| `{number}` | le numéro du rouleau, sinon le nom de son dossier |
| `{frame}` | le numéro de la vue, sur deux chiffres : `01`, `02`… |
| `{roll}` | le nom du dossier du rouleau |
| `{scan}` | le nom du fichier du scan, sans `.tiff` |

`{frame}` (ou `{scan}`) doit y être, pour que chaque vue ait son propre
fichier. La section montre le premier nom, ou pourquoi un nom ne convient
pas. C'est la clé `name` de `plenka.toml`, et `--name` de `plenka convert`
et `plenka scan-frames --convert`.

Les positifs exportés avant sous d'autres noms restent tels quels : le
rapport le signale, et on peut les retirer à la main.
