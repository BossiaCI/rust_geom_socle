# ADR-0008 : Polymorphisme des géométries

> **Summary (EN)** — Algorithms are generic and statically dispatched. Heterogeneous collections use a `#[non_exhaustive] enum Geometry<T>` (2D first). `dyn Trait` is reserved for boundaries such as FFI and plugins.

- **Statut** : proposé (2026-12-17), à accepter avant J3
- **Concerne** : `geom-core`, `geom-algo`, `geom-io`

## Contexte

Un SIG manipule des collections hétérogènes : une couche GeoJSON mélange points, lignes et polygones. Les algorithmes, eux, sont plus simples et plus rapides quand ils sont spécialisés par type. Les objets-traits (`Box<dyn Shape>`) empêchent l'inlining, posent des problèmes d'object safety avec les génériques, et allouent.

## Options envisagées

1. **`Box<dyn Shape>` partout** : extensible, mais lent, peu compatible avec les génériques numériques, et allocation obligatoire.
2. **Uniquement des types concrets** : rapide, mais impossible de représenter une couche mixte.
3. **Types concrets + `enum Geometry<T>`** pour l'hétérogène, avec `dyn` seulement aux frontières.

## Décision

Option 3.

- Types concrets : `Point`, `LineString`, `Polygon`, `MultiPoint`, `MultiLineString`, `MultiPolygon`, `Rect`, `Triangle`, etc.
- `#[non_exhaustive] pub enum Geometry<T>`, avec une variante par type et `GeometryCollection`. Les traits de mesure (`Area`, `Length`, `BoundingBox`, `Centroid`) sont implémentés sur chaque type, puis sur l'enum par délégation (un `match`).
  - Précision de J3 : l'enum a une variante par type du modèle OGC Simple Features (`Point`, `LineString`, `Polygon`, les trois `Multi…` et `GeometryCollection`). Les formes définies par quelques nombres (`Triangle`, `Rectangle`, `Aabb`, `Circle`, `Ellipse`, `Arc`, `Segment`) restent des types concrets ; les trois premières se convertissent en `Polygon`.
- `#[non_exhaustive]` permet d'ajouter des variantes (courbes en J10, 3D en J8) sans version majeure.
- `dyn Trait` n'apparaît qu'aux frontières : FFI, futurs plugins, et index spatial générique côté application si nécessaire.

## Conséquences

- Les utilisateurs doivent prévoir une branche `_` dans leurs `match`.
- L'enum 3D éventuelle (`Geometry3<T>`) sera décidée en J8, et non anticipée ici.
