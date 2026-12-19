# Changelog

All notable changes to the `geom` kernel are recorded here.
Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versioning: [SemVer](https://semver.org/).

## [Unreleased]

### Added

- `geom-num`: number traits `Scalar`, `Real`, `Float` and the `GeomFloat` shorthand.
- `geom-num`: `Tolerance`, `approx_eq` and `ulps_eq`.
- `geom-num`: exact predicates `orient2d`, `orient3d` and `incircle` for `f32`, `f64`, `i32` and `i64`. They return `None` outside a documented input domain; `*_unchecked` variants skip the check.
- `geom-linalg`: `Point`, `Vector`, `UnitVector` and `Matrix`, with the dimension in the type. `geom-core` re-exports points, vectors and matrices.
- `geom-linalg`: LU, QR, SVD and symmetric eigenvalue decompositions; determinant, inverse and least squares.
- `geom-linalg`: `Quaternion` and `UnitQuaternion` rotations, with `slerp`.
- `geom-linalg`: `Affine` and `Projective` transforms, and the `Transform` trait.
- `geom-core`: shapes `Segment`, `Line`, `Ray`, `Aabb`, `Triangle`, `Rectangle`, `Circle`, `Ellipse` and `Arc`; OGC types `LineString`, `LinearRing`, `Polygon`, collections, and `enum Geometry`.
- `geom-core`: traits `Area`, `SignedArea`, `Length`, `Perimeter`, `Centroid`, `BoundingBox`, `Contains` (exact for shapes defined by points) and `ClosestPoint`.
- `geom-io`: WKT reader and writer in 2D, behind the `wkt` feature.
- `geom`: `prelude` with the common types and traits.
- `geom-algo`: `segment_intersection`, `convex_hull`, `triangulate` (polygons with holes), `Simplify` (Douglas–Peucker and Visvalingam–Whyatt), `ClipByRect`, `Validate` (OGC validity), `hausdorff_distance` and `frechet_distance`.
- `geom-core`: `IndexedMesh`, `Geometry::for_each_point`.
- `geom-algo`: boolean operations on polygons, `BooleanOps` and `union_all`, with floating coordinates or on a grid (ADR-007).
- `geom-algo`: `Relate` and `IntersectionMatrix`: DE-9IM matrix and named predicates, exact.
- `geom-algo`: `Delaunay`, with imposed edges, `triangulate_delaunay` and `voronoi_cells`.
- `geom-algo`: `Buffer`, with a choice of joins and caps, and `SimplifyTopology`, which keeps common borders common.
- `geom-algo`: `segment_intersections`, and `split_at_intersections` with a `PrecisionModel` (floating or fixed grid with snap rounding).
- `geom-topo`: `PlanarGraph`, with a value on each side of the edges.
- `geom-num`: `Real::line_crossing`, accurate for nearly parallel lines; `Real::circle_center`; `Real::compare_distances`, exact; `Real::next_up` and `next_down`.
- `geom-index`: `RTree`, which can change, and `KdTree`, in any dimension, with the `SpatialIndex` queries; Z-order and Hilbert curves.
- `geom-geo`: `GeoGeometry`, a geometry with the Z and M coordinates of its points (ADR-005).
- `geom-geo`: `Ellipsoid`, with those of African coordinate systems; `Geodesic` for distances, azimuths, lengths and areas on an ellipsoid, adapted from GeographicLib (MIT); `haversine` and `vincenty`.
- `geom-geo`: `Projection`: Mercator, web Mercator, transverse Mercator and UTM, Lambert conformal conic, equirectangular. `Datum`, `Helmert` and `molodensky` to change datums. `Crs`: 430 coordinate systems by EPSG code, for Africa and the world.
- `geom-core`: `Geometry::try_map_points`.
- [Architecture guide](ARCHITECTURE.md), and a README for the `geom` crate.
- `geom-num`: `exp`, `ln`, `cbrt` and hyperbolic functions in `Float`.
- `geom-io`: WKB and EWKB (feature `wkb`), GeoJSON (feature `geojson`), `Feature`; conversions from and to `geo-types`, `glam` and `nalgebra` (features of the same names, ADR-011).
- `geom-linalg`: conversions from and to `mint` (feature `mint`).
- Development crates: SVG export with examples (`geom-viz`), `proptest` generators of valid polygons (`geom-testkit`).
- Layered workspace: `geom-num`, `geom-linalg`, `geom-core`, `geom-topo`, `geom-index`, `geom-algo`, `geom-curves`, `geom-geo`, `geom-io`, `geom` facade; development crates `geom-viz` and `geom-testkit`.
- `no_std` in every kernel crate, with `std` (default) and `libm` features.
- Shared lints, including a ban on `==` between floats (`clippy::float_cmp`).
- CI: formatting, Clippy, tests on 3 OSes, `no_std` (thumbv7em), Wasm, MSRV 1.96, docs, coverage, cargo-deny, layer-graph check.
- Dual license MIT OR Apache-2.0, license files shipped in every crate.
