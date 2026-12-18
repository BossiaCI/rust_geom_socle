// SPDX-License-Identifier: MIT OR Apache-2.0
//! Straight primitives: segment, line, ray.

use geom_linalg::{Point, UnitVector, Vector};
use geom_num::{Float, Scalar};

/// Segment between two points. They may be equal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Segment<T, const N: usize = 2> {
    /// First end.
    pub start: Point<T, N>,
    /// Second end.
    pub end: Point<T, N>,
}

impl<T, const N: usize> Segment<T, N> {
    /// Segment from `start` to `end`.
    pub const fn new(start: Point<T, N>, end: Point<T, N>) -> Self {
        Self { start, end }
    }
}

impl<T: Scalar, const N: usize> Segment<T, N> {
    /// Vector from the start to the end.
    #[must_use]
    pub fn to_vector(self) -> Vector<T, N> {
        self.end - self.start
    }
}

/// Line, infinite on both sides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line<T, const N: usize = 2> {
    /// Any point of the line.
    pub origin: Point<T, N>,
    /// Direction.
    pub direction: UnitVector<T, N>,
}

/// Half-line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray<T, const N: usize = 2> {
    /// End of the half-line.
    pub origin: Point<T, N>,
    /// Direction in which it is infinite.
    pub direction: UnitVector<T, N>,
}

macro_rules! impl_directed {
    ($($type:ident)*) => {$(
        impl<T: Float, const N: usize> $type<T, N> {
            /// From `a` towards `b`, or `None` if the points are equal or not finite.
            #[must_use]
            pub fn through(a: Point<T, N>, b: Point<T, N>) -> Option<Self> {
                let direction = (b - a).normalize()?;
                Some(Self { origin: a, direction })
            }

            /// Point at a signed distance from the origin.
            #[must_use]
            pub fn at(&self, distance: T) -> Point<T, N> {
                self.origin + self.direction * distance
            }
        }
    )*};
}
impl_directed!(Line Ray);
