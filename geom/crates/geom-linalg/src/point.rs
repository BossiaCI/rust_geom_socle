// SPDX-License-Identifier: MIT OR Apache-2.0
//! Points.

use core::array;
use core::ops::{Add, AddAssign, Index, IndexMut, Sub, SubAssign};

use geom_num::{Float, Real, Scalar};

use crate::Vector;
use crate::vector::named_coordinates;

/// Position in N dimensions.
///
/// Point − point = vector, point ± vector = point. Adding two points has no geometric
/// meaning and does not compile:
///
/// ```compile_fail
/// # use geom_linalg::Point;
/// let sum = Point::new([1.0, 2.0]) + Point::new([3.0, 4.0]);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Point<T, const N: usize> {
    coords: [T; N],
}

/// 2D point.
pub type Point2<T> = Point<T, 2>;
/// 3D point.
pub type Point3<T> = Point<T, 3>;

impl<T, const N: usize> Point<T, N> {
    /// Point with these coordinates.
    pub const fn new(coords: [T; N]) -> Self {
        Self { coords }
    }

    /// The coordinates, by reference.
    pub const fn as_array(&self) -> &[T; N] {
        &self.coords
    }
}

impl<T: Copy, const N: usize> Point<T, N> {
    /// The coordinates. The predicates of `geom-num` take them in this form.
    #[must_use]
    pub const fn to_array(self) -> [T; N] {
        self.coords
    }

    /// Applies a function to each coordinate.
    #[must_use]
    pub fn map<U>(self, f: impl FnMut(T) -> U) -> Point<U, N> {
        Point::new(self.coords.map(f))
    }

    /// Vector from the origin to this point.
    #[must_use]
    pub const fn to_vector(self) -> Vector<T, N> {
        Vector::new(self.coords)
    }
}

impl<T, const N: usize> From<[T; N]> for Point<T, N> {
    fn from(coords: [T; N]) -> Self {
        Self::new(coords)
    }
}

impl<T, const N: usize> From<Point<T, N>> for [T; N] {
    fn from(p: Point<T, N>) -> Self {
        p.coords
    }
}

/// Panics if the index is not less than N, like arrays.
impl<T, const N: usize> Index<usize> for Point<T, N> {
    type Output = T;

    #[inline]
    fn index(&self, i: usize) -> &T {
        &self.coords[i]
    }
}

impl<T, const N: usize> IndexMut<usize> for Point<T, N> {
    #[inline]
    fn index_mut(&mut self, i: usize) -> &mut T {
        &mut self.coords[i]
    }
}

named_coordinates!(Point: 2 => x 0 y 1; 3 => x 0 y 1 z 2;);

impl<T: Scalar, const N: usize> Point<T, N> {
    /// Point whose coordinates are all zero.
    #[must_use]
    pub fn origin() -> Self {
        Self::new([T::zero(); N])
    }

    /// Square of the distance. Cheaper than [`Point::distance`], and exact for integers.
    #[must_use]
    pub fn distance_squared(self, other: Self) -> T {
        (other - self).norm_squared()
    }
}

impl<T: Real, const N: usize> Point<T, N> {
    /// Point at a fraction `t` of the way to `other`: exactly `self` for 0 and `other` for 1.
    /// Values outside [0, 1] extrapolate.
    #[must_use]
    pub fn lerp(self, other: Self, t: T) -> Self {
        // From the closest end, so that large equal coordinates do not overflow.
        if t < T::zero() {
            return self + (other - self) * t;
        }
        if t > T::one() {
            return other + (other - self) * (t - T::one());
        }
        let s = T::one() - t;
        Self::new(array::from_fn(|i| self[i] * s + other[i] * t))
    }

    /// Middle of the segment to `other`.
    #[must_use]
    pub fn midpoint(self, other: Self) -> Self {
        // Halves first: the sum of two huge coordinates would overflow.
        self.lerp(other, T::one() / (T::one() + T::one()))
    }

    /// Whether no coordinate is infinite or NaN.
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.to_vector().is_finite()
    }
}

impl<T: Float, const N: usize> Point<T, N> {
    /// Distance between two points.
    #[must_use]
    pub fn distance(self, other: Self) -> T {
        (other - self).norm()
    }
}

impl<T: Scalar, const N: usize> Sub for Point<T, N> {
    type Output = Vector<T, N>;

    #[inline]
    fn sub(self, other: Self) -> Vector<T, N> {
        self.to_vector() - other.to_vector()
    }
}

impl<T: Scalar, const N: usize> Add<Vector<T, N>> for Point<T, N> {
    type Output = Self;

    #[inline]
    fn add(self, v: Vector<T, N>) -> Self {
        Self::new((self.to_vector() + v).to_array())
    }
}

impl<T: Scalar, const N: usize> Sub<Vector<T, N>> for Point<T, N> {
    type Output = Self;

    #[inline]
    fn sub(self, v: Vector<T, N>) -> Self {
        Self::new((self.to_vector() - v).to_array())
    }
}

impl<T: Scalar, const N: usize> AddAssign<Vector<T, N>> for Point<T, N> {
    #[inline]
    fn add_assign(&mut self, v: Vector<T, N>) {
        *self = *self + v;
    }
}

impl<T: Scalar, const N: usize> SubAssign<Vector<T, N>> for Point<T, N> {
    #[inline]
    fn sub_assign(&mut self, v: Vector<T, N>) {
        *self = *self - v;
    }
}
