// SPDX-License-Identifier: MIT OR Apache-2.0
//! 2D, 3D and nD geometric primitives and shapes, bounding boxes and measurement traits.
//!
//! Layer: **Domain**. Milestone(s): J3, J8. See `docs/PLAN.md`.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
//!
//! - Shapes: [`Segment`], [`Line`], [`Ray`], [`Aabb`], [`Triangle`], [`Rectangle`],
//!   [`Circle`], [`Ellipse`], [`Arc`].
//! - The OGC Simple Features model: [`LineString`], [`LinearRing`], [`Polygon`],
//!   collections, and [`Geometry`] for any of them (ADR-008).
//! - [`IndexedMesh`]: triangles that share their vertices.
//! - Measures: [`Area`], [`SignedArea`], [`Length`], [`Perimeter`], [`Centroid`],
//!   [`BoundingBox`].
//! - Points relative to shapes: [`Contains`], exact, and [`ClosestPoint`].
//!
//! ```
//! use geom_core::{Aabb, Area, Contains, LinearRing, Point, Polygon};
//!
//! let square = |a: f64, b: f64| Aabb::from_corners(Point::new([a, a]), Point::new([b, b]));
//! let hole = LinearRing::from_open(square(1.0, 2.0).corners().to_vec())?;
//! let exterior = LinearRing::from_open(square(0.0, 4.0).corners().to_vec())?;
//! let polygon = Polygon::new(exterior, vec![hole]);
//! assert_eq!(polygon.area(), 15.0);
//! assert!(polygon.contains(&Point::new([3.0, 3.0])));
//! assert!(!polygon.contains(&Point::new([1.5, 1.5])));
//! # Ok::<(), geom_core::Error>(())
//! ```
//!
//! Points, vectors and matrices come from `geom-linalg` and are re-exported here, with the numbers and
//! predicates of `geom-num` in [`num`]: upper layers only depend on this crate.
#![no_std]

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;

pub use geom_linalg::{
    Matrix, Matrix2, Matrix3, Matrix4, Point, Point2, Point3, Vector, Vector2, Vector3, Vector4,
};
pub use geom_num as num;

mod aabb;
mod closest;
mod error;
mod geometry;
mod linear;
mod location;
mod measure;
mod mesh;
mod shapes;

pub use aabb::Aabb;
pub use closest::ClosestPoint;
pub use error::Error;
pub use geometry::{
    Geometry, GeometryCollection, LineString, LinearRing, MultiLineString, MultiPoint,
    MultiPolygon, Polygon, Polyline,
};
pub use linear::{Line, Ray, Segment};
pub use location::{Contains, Location};
pub use measure::{Area, AreaCoord, BoundingBox, Centroid, Length, Perimeter, SignedArea};
pub use mesh::IndexedMesh;
pub use shapes::{Arc, Circle, Ellipse, Rectangle, Triangle};
