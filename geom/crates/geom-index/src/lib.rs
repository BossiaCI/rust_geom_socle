// SPDX-License-Identifier: MIT OR Apache-2.0
//! Spatial indexes: R-tree, k-d tree, quadtree, octree, BVH, space-filling curves.
//!
//! Layer: **Algorithms**. Milestone(s): J5, J8. See `docs/PLAN.md`.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
//!
//! - [`RTree`]: boxes with a value, in any dimension; can change.
//! - [`KdTree`]: points with a value, in any dimension; more compact, cannot change.
//! - [`SpatialIndex`]: the queries they share.
//! - [`curve`]: order of points along a Z-order or Hilbert curve.
//!
//! ```
//! use geom_core::{Aabb, Point};
//! use geom_index::{RTree, SpatialIndex};
//!
//! let city = |name, x: f64, y: f64| {
//!     let p = Point::new([x, y]);
//!     (Aabb::from_corners(p, p), name)
//! };
//! let mut cities = RTree::bulk_load(vec![
//!     city("Dakar", -17.45, 14.69),
//!     city("Abidjan", -4.01, 5.35),
//!     city("Nairobi", 36.82, -1.29),
//! ]);
//! let (aabb, name) = city("Luanda", 13.23, -8.84);
//! cities.insert(aabb, name);
//!
//! let west = Aabb::from_corners(Point::new([-20.0, 0.0]), Point::new([0.0, 20.0]));
//! assert_eq!(cities.query_aabb(west).count(), 2);
//! let (_, nearest) = cities.nearest(Point::new([15.3, -4.3])).unwrap();
//! assert_eq!(*nearest, "Luanda");
//! ```
#![no_std]

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;

use alloc::vec::Vec;

use geom_core::num::Real;
use geom_core::{Aabb, Point};

pub mod curve;
mod kd_tree;
mod nearest;
mod r_tree;

pub use kd_tree::KdTree;
pub use r_tree::RTree;

/// Queries by position over a set of items.
///
/// Results come in no particular order, unless stated otherwise. Distances are Euclidean.
/// They are compared squared: below about 1e-150 or beyond 1e150 in `f64` (1e-19 and 1e18 in
/// `f32`), the nearest item may be confused with another one.
///
/// An item with a NaN coordinate is kept, but no query finds it.
pub trait SpatialIndex<T: Real, const N: usize>: Sized {
    /// What the index contains: a place and a value.
    type Item;

    /// Index of these items. Much faster than adding them one by one.
    #[must_use]
    fn bulk_load(items: Vec<Self::Item>) -> Self;

    /// Number of items.
    #[must_use]
    fn len(&self) -> usize;

    /// Whether there are no items.
    #[must_use]
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// All items.
    fn iter(&self) -> impl Iterator<Item = &Self::Item>;

    /// Items that share at least a point with the window, sides included.
    fn query_aabb(&self, window: Aabb<T, N>) -> impl Iterator<Item = &Self::Item>;

    /// Items at this distance from the center or less, up to rounding. None if the radius
    /// is negative or NaN.
    fn within_radius(&self, center: Point<T, N>, radius: T) -> impl Iterator<Item = &Self::Item>;

    /// Nearest item. Any of them if several are at the same distance, which includes
    /// distances whose squares are all infinite, or all rounded to 0.
    #[must_use]
    fn nearest(&self, point: Point<T, N>) -> Option<&Self::Item>;

    /// The `count` nearest items, or all if there are fewer, nearest first.
    #[must_use]
    fn nearest_k(&self, point: Point<T, N>, count: usize) -> Vec<&Self::Item>;
}
