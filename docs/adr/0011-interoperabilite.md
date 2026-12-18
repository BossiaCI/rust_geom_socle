# ADR-0011 : Interopérabilité avec l'écosystème Rust

> **Summary (EN)** — Conversions to `geo-types`, `nalgebra` and `glam` live in `geom-io`, each behind its own feature. Because of Rust's orphan rule, `geom-io` cannot implement `From` between two foreign types, so it exposes extension traits (`ToGeoTypes`, `FromGeoTypes`, …). `mint`, the ecosystem's interop pivot, is the exception: `geom-linalg` implements real `From`/`Into` with `mint` behind a `mint` feature.

- **Statut** : proposé (2026-12-17), à accepter avant J5
- **Concerne** : `geom-io`, `geom-linalg`, `scripts/check-layers.py`

## Contexte

`PLAN.md` prévoyait des conversions `From`/`Into` vers `geo-types`, `nalgebra`, `glam` et `mint` dans `geom-io`. C'est **impossible tel quel** à cause de la règle des orphelins. `Point`, `Vector` et `Matrix` sont définis dans `geom-linalg` (ADR-0003). `impl From<geo_types::Point> for geom_linalg::Point` ne peut donc être écrit que dans `geom-linalg` ou dans `geo-types`, et pas dans `geom-io`, qui ne définit aucun des deux types. Les géométries (`Polygon`, etc.), elles, sont définies dans `geom-core`.

Or mettre ces dépendances dans `geom-linalg` ou `geom-core` violerait la liste blanche du noyau (ADR-0013).

## Options envisagées

1. **`From` dans `geom-core` et `geom-linalg`, derrière des features** : ergonomique, mais quatre dépendances externes dans les crates centraux.
2. **Traits d'extension dans `geom-io`** : `point.to_geo_types()`, `Point::from_geo_types(p)`. Le noyau reste propre, mais la syntaxe est un peu moins idiomatique.
3. **Types enveloppes** (`Wrap<geo_types::Point>`) : lourd à l'usage.
4. **Mixte** : `mint` en `From` dans `geom-linalg` (crate minuscule, sans dépendance, conçu pour cela), et des traits d'extension pour le reste.

## Décision

Option 4.

- `geom-linalg`, qui définit `Point`, `Vector` et `Matrix`, feature `mint` : `From`/`Into` entre ces types et `mint::Vector2/3/4`, `mint::Point2/3` et `mint::ColumnMatrix*`. `nalgebra` et `glam` savent convertir depuis et vers `mint` (derrière leur propre feature `mint`), donc la conversion passe par lui sans code supplémentaire.
- `geom-io`, avec les features `geo-types`, `nalgebra` et `glam` :
  - traits d'extension `ToGeoTypes`/`FromGeoTypes` (et équivalents), y compris pour les géométries complètes (`Polygon`, `MultiPolygon`), que `mint` ne couvre pas ;
  - aucune feature active par défaut.
- `scripts/check-layers.py` sera mis à jour au moment de la mise en œuvre : `mint` sera autorisé dans `geom-linalg`, en dépendance optionnelle uniquement.

## Conséquences

- `geom-linalg` réexporte `mint` (`pub use mint;`) derrière sa feature, et la façade le réexporte sous `geom::mint`. Le crate consommateur n'a donc pas besoin de déclarer `mint` lui-même.
- Pour `glam` et `nalgebra`, `let v: glam::Vec3 = geom::mint::Vector3::from(p).into();` fonctionne sans code spécifique, à condition d'activer la feature `mint` de `glam` ou de `nalgebra` dans le crate consommateur. La feature `mint` de `geom` ne l'active pas pour eux.
- Pour `geo-types`, l'appel est explicite (`.to_geo_types()`) : c'est documenté dans le guide de migration.
- Les tests d'aller-retour (geom → externe → geom) sont obligatoires, pour chaque feature, dans la CI « all features ».
