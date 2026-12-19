// SPDX-License-Identifier: MIT OR Apache-2.0
//! Geometric algorithms: intersections, hulls, triangulations, boolean operations, DE-9IM.
//!
//! Layer: **Algorithms**. Milestone(s): J4, J6, J8. See `docs/PLAN.md`.
//!
//! - [`segment_intersection`]: exact kind of intersection of two segments;
//!   [`segment_intersections`], of many.
//! - [`split_at_intersections`]: parts that do not cross, with a [`PrecisionModel`].
//! - [`BooleanOps`]: union, intersection and differences of polygons; [`union_all`].
//! - [`Relate`]: topological relations (DE-9IM) between two geometries of any types.
//! - [`convex_hull`], [`triangulate`], and triangles less thin with [`triangulate_delaunay`].
//! - [`Delaunay`]: triangulation of points, with or without imposed edges; [`voronoi_cells`].
//! - [`Buffer`]: what is within a distance of a geometry.
//! - [`Simplify`]: fewer points; [`SimplifyTopology`]: without creating crossings. [`ClipByRect`]: the part inside a box.
//! - [`Validate`]: OGC validity, with the kind and place of each problem.
//! - [`hausdorff_distance`], [`frechet_distance`].
//!
//! Intersections, hulls, triangulations, clipping, relations and validation decide with exact predicates:
//! rounding only affects the coordinates of new points. Simplification and distances between
//! lists compare rounded measures.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
#![no_std]

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;

mod boolean;
mod buffer;
mod clip;
mod delaunay;
mod distance;
mod error;
mod exact;
mod hull;
mod intersection;
mod noding;
mod relate;
mod simplify;
mod simplify_topology;
mod triangulate;
mod validate;
mod voronoi;

pub use boolean::{BooleanOp, BooleanOps, union_all};
pub use buffer::{Buffer, BufferStyle, Cap, Join};
pub use clip::ClipByRect;
pub use delaunay::{Delaunay, triangulate_delaunay};
pub use distance::{frechet_distance, hausdorff_distance};
pub use error::Error;
pub use hull::{SidePoints, convex_hull};
pub use intersection::{SegmentIntersection, segment_intersection};
pub use noding::{PrecisionModel, SegmentPart, segment_intersections, split_at_intersections};
pub use relate::{IntersectionMatrix, Relate};
pub use simplify::Simplify;
pub use simplify_topology::SimplifyTopology;
pub use triangulate::triangulate;
pub use validate::{Validate, ValidationError, ValidationErrorKind};
pub use voronoi::voronoi_cells;
