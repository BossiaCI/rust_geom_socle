# Architecture of `geom`

For people who use several parts of the kernel, or who change it. The reasons for each choice are in the [decision records](../docs/adr/README.md), in French.

## Layers

Each crate is a layer, and depends only on lower ones. CI refuses any other dependency (`scripts/check-layers.py`).

| Crate | Content | Depends on |
|---|---|---|
| `geom-num` | Number traits, tolerances, exact predicates | — |
| `geom-linalg` | Points, vectors, matrices, transforms | `geom-num` |
| `geom-core` | Shapes, the OGC model, measures, location of points | `geom-linalg` |
| `geom-index` | R-tree, k-d tree, space-filling curves | `geom-core` |
| `geom-topo` | Planar graph | `geom-core` |
| `geom-algo` | Boolean operations, relations, buffers, triangulations, simplification, validity | `geom-index`, `geom-topo` |
| `geom-curves` | Nothing yet: Bezier curves and NURBS will come | `geom-core` |
| `geom-geo` | Ellipsoids, geodesics, projections, coordinate systems | `geom-core` |
| `geom-io` | WKT, WKB, GeoJSON; conversions to `geo-types`, `glam`, `nalgebra` | the ones above |
| `geom` | Facade: all of them, and the `prelude` | all |

Applications usually depend on `geom` only. A library can take just the layer it needs.

Two more crates are for development, and not published: `geom-testkit` (test data and generators) and `geom-viz` (SVG).

## Numbers

Algorithms ask for the weakest trait they need:

- `Scalar`: integers and floating-point numbers;
- `Real`: with division and square root;
- `Float`: with sines and other functions, which need `std` or `libm`;
- `ExactPredicates`: where the side of a line is known without rounding errors.

Most code uses `f64`. Geodesy only accepts `f64`, except `haversine`: `f32` has a precision of 1 m at the scale of the Earth.

## Exact decisions, rounded coordinates

This is the main rule of `geom-algo`. A question such as "is this point to the left of this line?" always gets the exact answer (`orient2d`, `incircle`). Coordinates of new points are rounded, and no later decision trusts them as if they were exact.

- `Relate`, `Validate`, `triangulate`, `Delaunay` and `convex_hull` build no point: their results are exact.
- `BooleanOps` and `Buffer` build points where lines cross. They first move lines to the rounded points, then find which parts are inside. With `PrecisionModel::Fixed`, all points are on a grid.
- Tolerances are always an argument, never hidden (`Tolerance`).

Points beyond a documented domain, infinite or NaN give an error, not a wrong answer.

## Errors

Functions that can fail return `Result`, with one `Error` type per crate. The kernel does not panic, except in operators such as `a[i]` where Rust users expect it. Lints enforce this: no `unwrap`, `expect` or `panic!` outside tests.

## Geometries

- Each shape has its type. `Geometry` is an `enum` of the OGC ones, for data whose type is known only when the program runs.
- `LinearRing` is always closed. Constructors check what is cheap to check, and `Validate` the rest, such as rings that cross.
- `GeoGeometry` adds altitudes and measures next to a 2D geometry, so that all 2D algorithms work on it.
- `Feature` (in `geom-io`) adds attributes.

## Coordinates on the Earth

Points are always `[x, y]`: longitude then latitude, or east then north. Angles are in degrees, lengths in meters.

2D algorithms see a plane. Three ways to use them with data from the Earth:

1. convert to a map with `Crs::convert_geometry`, for anything local: areas, buffers, distances over a city or a country;
2. use `Geodesic` directly on longitudes and latitudes, for lengths, areas and distances at any scale;
3. stay in degrees for questions without measures: what contains what, unions, relations. Sides are then straight lines in degrees, not the shortest paths.

## Without the standard library

All crates are `no_std`, with `alloc`. Features: `std` (default), or `libm` for math functions without it. Without either, what needs these functions is absent.

## Tests

- Properties on random cases (`proptest`), compared with another way to find the result: integers of any size, a grid of cells, a linear search.
- Reference data: the JTS test suite, the tests of GeographicLib, results of PROJ. `scripts/fetch-data` downloads the large ones; their tests are skipped without them.
- Fuzzing of the readers and of boolean operations, in `geom/fuzz`.
