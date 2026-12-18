# ADR-0005 : Coordonnées SIG (Z et M)

> **Summary (EN)** — The geometric core only knows `Point<T, N>`. OGC Z and M ordinates live in `geom-geo` / `geom-io`: each GIS geometry declares its layout once (`XY`, `XYZ`, `XYM`, `XYZM`) and stores its coordinates accordingly. Z is always preserved (3D readiness, R8); M is carried through vertex-preserving operations; operations that create vertices interpolate M along the source segments where it is defined, and otherwise drop it, with the rule documented per operation.

- **Statut** : proposé (2026-12-17), à accepter avant J5 (WKB) et J7
- **Concerne** : `geom-core`, `geom-geo`, `geom-io`, `sig`, `carto`

## Contexte

Les données SIG réelles (Shapefile, GeoPackage, WKB/EWKB, GPX) portent souvent une altitude Z et une mesure M (distance kilométrique d'une route, horodatage). M n'est pas une dimension spatiale : on ne doit ni le tourner ni le projeter. Les perdre à l'import est inacceptable pour un SIG (incohérence I13). Le Z doit en outre rester disponible pour la 3D (règle R8).

## Options envisagées

1. **Ignorer Z et M** : rejeté, car des données sont perdues.
2. **Coordonnée unique `{ x, y, z: Option, m: Option }`** : simple, mais coûteuse en mémoire, et une même géométrie peut mélanger des points avec et sans Z.
3. **Disposition déclarée par géométrie** (comme dans WKB) : `Dims::{Xy, Xyz, Xym, Xyzm}`, avec des coordonnées stockées de façon homogène.

## Décision

Option 3.

- Le cœur (`geom-core`, `geom-algo`) ne manipule que des `Point<T, 2>` ou `Point<T, 3>`.
- `geom-geo` définit les géométries SIG (`GeoGeometry<T>`), qui portent un `Dims` et leurs coordonnées. Elles fournissent des vues :
  - vers `Point<T, 2>`, pour les algorithmes planaires ;
  - vers `Point<T, 3>`, quand Z est présent.
- Pour M :
  - les opérations qui conservent les sommets (projection, simplification, découpe par sous-ensemble) conservent M ;
  - celles qui créent des sommets (booléens, buffer) interpolent M le long des segments d'origine quand c'est défini, et sinon l'abandonnent. La règle est documentée pour chaque opération.
- Z est projeté (changement de datum vertical) seulement quand le système de coordonnées le décrit. Sinon il est conservé tel quel.

## Conséquences

- Le cœur reste simple et rapide.
- WKB/EWKB, GeoPackage et Shapefile font des allers-retours sans perte (tests d'aller-retour en J5 et J7).
- Le relief et la 3D géospatiale (étape 7) n'exigent aucune migration des données.
