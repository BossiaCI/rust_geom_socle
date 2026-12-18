# ADR-0016 : Modèle de style cartographique

> **Summary (EN)** — Map styles use a documented subset of the MapLibre Style Specification (v8, JSON), reimplemented from the specification, so existing styles and tooling can be reused. Unsupported properties are reported at load time, never silently ignored. The supported subset is listed in a conformance table.

- **Statut** : proposé (2026-12-17), à accepter avant M12 (`plat-style`)
- **Concerne** : `plat-style`, `carto`, `sig`

## Contexte

L'application de cartes et le SIG doivent styliser des tuiles vectorielles : couleurs et épaisseurs selon le zoom, étiquettes, icônes. Créer un format propre isole le projet. Les outils (Maputnik) et les styles existants (OpenMapTiles, Protomaps) suivent la spécification de MapLibre.

## Options envisagées

1. **Format propre** : sur mesure, mais sans outils ni styles existants.
2. **Spécification de style MapLibre (v8)** : de nombreux styles et outils existent. Mais la spécification est vaste, avec un langage d'expressions riche.
3. **CartoCSS / SLD** : CartoCSS est en déclin. SLD (OGC) est utile pour échanger avec QGIS et GeoServer, mais lourd et pensé pour le serveur.

## Décision

Option 2, sous forme de sous-ensemble.

- Couches : `background`, `fill`, `line`, `symbol`, `circle` et `raster` en C2 ; `hillshade` et `fill-extrusion` à l'étape 7 (T3).
- Expressions : `get`, `has`, `match`, `case`, `coalesce`, `step`, `interpolate` (linéaire, exponentielle), `zoom`, les comparaisons et opérations arithmétiques, `to-string`, `concat`. Les autres sont ajoutées à la demande.
- Le style est chargé avec un rapport : toute propriété ou expression non prise en charge produit un avertissement, jamais un échec silencieux.
- Un tableau de conformité (`docs/style-conformance.md`, créé avec `plat-style` en M12 et tenu à jour à chaque ajout) donne, pour chaque propriété, son état (pris en charge, partiel, non pris en charge).
- C'est une réimplémentation à partir de la spécification : aucun code de MapLibre n'est copié.
- L'import ou l'export SLD pour le SIG sera décidé plus tard, dans un ADR à part.

## Conséquences

- Les styles Protomaps et OpenMapTiles sont utilisables comme points de départ (vérifié en C2 sur 20 vues de référence).
- Le sous-ensemble est un engagement : en sortir demande de compléter le tableau de conformité.
