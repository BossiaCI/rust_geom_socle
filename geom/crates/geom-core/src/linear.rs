// SPDX-License-Identifier: MIT OR Apache-2.0
//! Straight primitives: segment, line, ray.

use geom_linalg::{Point, UnitVector, Vector};
use geom_num::{Float, Real, Scalar};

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

/// 2¹⁰: large enough for the sums and differences of a few divided coordinates.
fn unit<T: Real>() -> T {
    (0..10).fold(T::one(), |x, _| x + x)
}

/// Result of a computation whose intermediate values may overflow: if it is not finite,
/// computes again with smaller coordinates. The result must be a position, so that it
/// follows the scale.
pub(crate) fn rescaled<T: Real, const N: usize, const K: usize>(
    points: [Point<T, N>; K],
    compute: impl Fn([Point<T, N>; K]) -> Point<T, N>,
) -> Point<T, N> {
    let result = compute(points);
    if result.is_finite() {
        return result;
    }
    compute(points.map(|p| p.map(|x| x / unit()))).map(|x| x * unit())
}

/// Vector from `a` to `b`, divided by a factor, also returned, if it is long: its length
/// and dot products then do not overflow.
pub(crate) fn difference<T: Real, const N: usize>(
    a: Point<T, N>,
    b: Point<T, N>,
) -> (Vector<T, N>, T) {
    let v = b - a;
    if v.max_norm() <= T::one() {
        return (v, T::one());
    }
    let [a, b] = [a, b].map(|p| p.map(|x| x / unit()));
    (b - a, unit())
}

/// Direction from `a` to `b`, or `None` if they are equal or not finite.
pub(crate) fn direction<T: Float, const N: usize>(
    a: Point<T, N>,
    b: Point<T, N>,
) -> Option<UnitVector<T, N>> {
    (b - a)
        .normalize()
        .or_else(|| difference(a, b).0.normalize())
}

macro_rules! impl_directed {
    ($($type:ident)*) => {$(
        impl<T: Float, const N: usize> $type<T, N> {
            /// From `a` towards `b`, or `None` if the points are equal or not finite.
            #[must_use]
            pub fn through(a: Point<T, N>, b: Point<T, N>) -> Option<Self> {
                let direction = direction(a, b)?;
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
