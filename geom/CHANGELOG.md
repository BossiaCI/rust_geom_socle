# Changelog

All notable changes to the `geom` kernel are recorded here.
Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versioning: [SemVer](https://semver.org/).

## [Unreleased]

### Added

- `geom-num`: number traits `Scalar`, `Real`, `Float` and the `GeomFloat` shorthand.
- `geom-num`: `Tolerance`, `approx_eq` and `ulps_eq`.
- `geom-num`: exact predicates `orient2d`, `orient3d` and `incircle` for `f32`, `f64`, `i32` and `i64`. They return `None` outside a documented input domain; `*_unchecked` variants skip the check.
- Layered workspace: `geom-num`, `geom-linalg`, `geom-core`, `geom-topo`, `geom-index`, `geom-algo`, `geom-curves`, `geom-geo`, `geom-io`, `geom` facade; development crates `geom-viz` and `geom-testkit`.
- `no_std` in every kernel crate, with `std` (default) and `libm` features.
- Shared lints, including a ban on `==` between floats (`clippy::float_cmp`).
- CI: formatting, Clippy, tests on 3 OSes, `no_std` (thumbv7em), Wasm, MSRV 1.96, docs, coverage, cargo-deny, layer-graph check.
- Dual license MIT OR Apache-2.0, license files shipped in every crate.
