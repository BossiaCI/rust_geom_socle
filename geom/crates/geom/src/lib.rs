// SPDX-License-Identifier: MIT OR Apache-2.0
//! Geometry kernel, generic over dimension and precision: facade and prelude.
//!
//! Layer: **Facade**. Milestone(s): -. See `docs/PLAN.md`.
//!
//! Start with the [`prelude`]. Each module is a crate, which can also be used alone:
//!
//! - [`num`]: number traits, tolerances, exact predicates;
//! - [`linalg`]: points, vectors, matrices, transforms;
//! - [`shapes`]: segments, polygons, collections, and their measures;
//! - [`index`]: R-tree and k-d tree;
//! - [`topo`]: planar graph;
//! - [`algo`]: boolean operations, relations, buffers, triangulations, simplification;
//! - [`geo`]: geodesics, map projections, coordinate systems by EPSG code;
//! - [`io`]: WKT, WKB and `GeoJSON`, with the features `wkt`, `wkb` and `geojson`;
//! - [`curves`]: nothing yet.
//!
//! The [architecture guide] explains how they work together.
//!
//! [architecture guide]: https://github.com/BossiaCI/rust_geom_socle/blob/main/geom/ARCHITECTURE.md
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
#![no_std]

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;

pub use geom_algo as algo;
pub use geom_core as shapes;
pub use geom_curves as curves;
pub use geom_geo as geo;
pub use geom_index as index;
pub use geom_io as io;
pub use geom_linalg as linalg;
#[cfg(feature = "mint")]
pub use geom_linalg::mint;
pub use geom_num as num;
pub use geom_topo as topo;

/// Version of the `geom` crate, as published.
///
/// ```
/// assert!(geom::VERSION.starts_with("0."));
/// ```
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Commonly used types and traits.
///
/// ```
/// use geom::prelude::*;
///
/// let circle = Circle::new(Point::new([0.0, 0.0]), 2.0)?;
/// assert!(circle.contains(&Point::new([1.0, 1.0])));
/// # Ok::<(), geom::shapes::Error>(())
/// ```
pub mod prelude {
    pub use geom_algo::{
        BooleanOps, Buffer, ClipByRect, Delaunay, Relate, Simplify, SimplifyTopology, Validate,
        convex_hull, triangulate,
    };
    pub use geom_core::{
        Aabb, Arc, Area, BoundingBox, Centroid, Circle, ClosestPoint, Contains, Ellipse, Geometry,
        GeometryCollection, Length, Line, LineString, LinearRing, Location, MultiLineString,
        MultiPoint, MultiPolygon, Perimeter, Polygon, Ray, Rectangle, Segment, SignedArea,
        Triangle,
    };
    #[cfg(any(feature = "std", feature = "libm"))]
    pub use geom_geo::{Crs, Geodesic};
    pub use geom_geo::{Ellipsoid, GeoGeometry};
    pub use geom_index::{KdTree, RTree, SpatialIndex};
    pub use geom_io::Feature;
    pub use geom_linalg::{
        Affine, Affine2, Affine3, Matrix, Matrix2, Matrix3, Matrix4, Point, Point2, Point3,
        Transform, UnitQuaternion, UnitVector, Vector, Vector2, Vector3,
    };
    pub use geom_num::{
        ExactPredicates, Float, GeomFloat, Orientation, Real, Scalar, Tolerance, approx_eq,
    };
}

#[cfg(all(doctest, feature = "std"))]
#[doc = include_str!("../README.md")]
struct Readme;

#[cfg(test)]
mod tests {
    use super::VERSION;

    /// Smoke test: the facade links every layer and exposes a SemVer version.
    #[test]
    fn version_is_semver() {
        let parts: alloc::vec::Vec<&str> = VERSION.split('.').collect();
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|p| p.parse::<u32>().is_ok()));
    }
}
