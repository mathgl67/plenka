# Exporter

**Exporter les positifs** écrit les positifs dans le dossier `positives/`
du rouleau, comme le ferait [`plenka convert`](converting.md), avec les
informations du rouleau écrites dans chacun.

La section **Export** des réglages, sous les autres, règle ce qui est
écrit ; elle est enregistrée dans `plenka.toml` avec les autres réglages.

| Réglage | |
|---|---|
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
