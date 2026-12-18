// SPDX-License-Identifier: MIT OR Apache-2.0
//! Axis-aligned boxes.

use core::array;

use geom_linalg::{Point, Vector};
use geom_num::{Real, Scalar};

/// Axis-aligned box, sides included. Never empty, but its sides may be zero.
///
/// Coordinates must not be NaN.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Aabb<T, const N: usize = 2> {
    min: Point<T, N>,
    max: Point<T, N>,
}

fn smallest<T: Scalar>(a: T, b: T) -> T {
    if b < a { b } else { a }
}

fn largest<T: Scalar>(a: T, b: T) -> T {
    if b > a { b } else { a }
}

impl<T: Scalar, const N: usize> Aabb<T, N> {
    /// Box with these two opposite corners, in any order.
    #[must_use]
    pub fn from_corners(a: Point<T, N>, b: Point<T, N>) -> Self {
        Self {
            min: Point::new(array::from_fn(|i| smallest(a[i], b[i]))),
            max: Point::new(array::from_fn(|i| largest(a[i], b[i]))),
        }
    }

    /// Smallest box around points, or `None` if there are none.
    pub fn from_points(points: impl IntoIterator<Item = Point<T, N>>) -> Option<Self> {
        let boxes = points.into_iter().map(|p| Self { min: p, max: p });
        boxes.reduce(|a, b| a.union(&b))
    }

    /// Corner with the smallest coordinates.
    #[must_use]
    pub fn min(&self) -> Point<T, N> {
        self.min
    }

    /// Corner with the largest coordinates.
    #[must_use]
    pub fn max(&self) -> Point<T, N> {
        self.max
    }

    /// Length of the sides.
    #[must_use]
    pub fn size(&self) -> Vector<T, N> {
        self.max - self.min
    }

    /// Smallest box around both.
    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        Self {
            min: Point::new(array::from_fn(|i| smallest(self.min[i], other.min[i]))),
            max: Point::new(array::from_fn(|i| largest(self.max[i], other.max[i]))),
        }
    }

    /// Whether the boxes share at least a point. Touching is enough.
    #[must_use]
    pub fn intersects(&self, other: &Self) -> bool {
        (0..N).all(|i| self.min[i] <= other.max[i] && other.min[i] <= self.max[i])
    }

    /// Common part, or `None` if the boxes do not touch.
    #[must_use]
    pub fn intersection(&self, other: &Self) -> Option<Self> {
        self.intersects(other).then(|| Self {
            min: Point::new(array::from_fn(|i| largest(self.min[i], other.min[i]))),
            max: Point::new(array::from_fn(|i| smallest(self.max[i], other.max[i]))),
        })
    }
}

impl<T: Real, const N: usize> Aabb<T, N> {
    /// Center.
    #[must_use]
    pub fn center(&self) -> Point<T, N> {
        self.min.midpoint(self.max)
    }
}

impl<T: Scalar> Aabb<T, 2> {
    /// Corners, counterclockwise from the smallest one.
    #[must_use]
    pub fn corners(&self) -> [Point<T, 2>; 4] {
        let (a, b) = (self.min, self.max);
        [a, Point::new([b.x(), a.y()]), b, Point::new([a.x(), b.y()])]
    }
}
