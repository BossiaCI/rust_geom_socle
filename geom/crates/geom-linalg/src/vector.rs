// SPDX-License-Identifier: MIT OR Apache-2.0
//! Vectors and unit vectors.

use core::array;
use core::iter::Sum;
use core::ops::{
    Add, AddAssign, Div, DivAssign, Index, IndexMut, Mul, MulAssign, Neg, Sub, SubAssign,
};

use geom_num::{Float, Real, Scalar};

/// Displacement or direction in N dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Vector<T, const N: usize> {
    coords: [T; N],
}

/// 2D vector.
pub type Vector2<T> = Vector<T, 2>;
/// 3D vector.
pub type Vector3<T> = Vector<T, 3>;
/// 4D vector.
pub type Vector4<T> = Vector<T, 4>;

impl<T, const N: usize> Vector<T, N> {
    /// Vector with these coordinates.
    pub const fn new(coords: [T; N]) -> Self {
        Self { coords }
    }

    /// The coordinates, by reference.
    pub const fn as_array(&self) -> &[T; N] {
        &self.coords
    }
}

impl<T: Copy, const N: usize> Vector<T, N> {
    /// The coordinates.
    #[must_use]
    pub const fn to_array(self) -> [T; N] {
        self.coords
    }

    /// Applies a function to each coordinate.
    #[must_use]
    pub fn map<U>(self, f: impl FnMut(T) -> U) -> Vector<U, N> {
        Vector::new(self.coords.map(f))
    }
}

impl<T, const N: usize> From<[T; N]> for Vector<T, N> {
    fn from(coords: [T; N]) -> Self {
        Self::new(coords)
    }
}

impl<T, const N: usize> From<Vector<T, N>> for [T; N] {
    fn from(v: Vector<T, N>) -> Self {
        v.coords
    }
}

/// Panics if the index is not less than N, like arrays.
impl<T, const N: usize> Index<usize> for Vector<T, N> {
    type Output = T;

    #[inline]
    fn index(&self, i: usize) -> &T {
        &self.coords[i]
    }
}

impl<T, const N: usize> IndexMut<usize> for Vector<T, N> {
    #[inline]
    fn index_mut(&mut self, i: usize) -> &mut T {
        &mut self.coords[i]
    }
}

/// Named access to the coordinates of small vectors and points.
macro_rules! named_coordinates {
    ($type:ident: $($n:literal => $($name:ident $i:literal)*;)*) => {$(
        impl<T: Copy> $type<T, $n> {$(
            #[doc = concat!("Coordinate ", stringify!($name), ".")]
            #[inline]
            #[must_use]
            pub const fn $name(self) -> T {
                self.to_array()[$i]
            }
        )*}
    )*};
}
pub(crate) use named_coordinates;

named_coordinates!(Vector: 2 => x 0 y 1; 3 => x 0 y 1 z 2; 4 => x 0 y 1 z 2 w 3;);

impl<T: Scalar, const N: usize> Vector<T, N> {
    /// Vector whose coordinates are all zero.
    #[must_use]
    pub fn zero() -> Self {
        Self::new([T::zero(); N])
    }

    #[inline]
    fn zip(self, other: Self, f: impl Fn(T, T) -> T) -> Self {
        Self::new(array::from_fn(|i| f(self[i], other[i])))
    }

    /// Dot product.
    #[inline]
    #[must_use]
    pub fn dot(self, other: Self) -> T {
        (0..N).fold(T::zero(), |sum, i| sum + self[i] * other[i])
    }

    /// Square of the length. Cheaper than [`Vector::norm`], and exact for integers.
    #[inline]
    #[must_use]
    pub fn norm_squared(self) -> T {
        self.dot(self)
    }
}

impl<T: Real, const N: usize> Vector<T, N> {
    /// Largest magnitude of a coordinate (infinity norm); 0 if N is 0.
    #[must_use]
    pub fn max_norm(self) -> T {
        self.coords.iter().fold(T::zero(), |m, x| m.max(x.abs()))
    }

    /// Whether no coordinate is infinite or NaN.
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.coords.iter().all(|x| x.is_finite())
    }
}

impl<T: Float, const N: usize> Vector<T, N> {
    /// Length. Accurate even if the squares of the coordinates overflow or underflow.
    #[inline]
    #[must_use]
    pub fn norm(self) -> T {
        let squared = self.norm_squared();
        if squared.is_finite() && squared * T::EPSILON >= T::MIN_POSITIVE {
            return squared.sqrt();
        }
        let scale = self.max_norm();
        if scale > T::zero() && self.is_finite() {
            scale * (self / scale).norm_squared().sqrt()
        } else {
            // Zero, infinite or NaN coordinates.
            squared.sqrt()
        }
    }

    /// Vector of length 1 in the same direction, or `None` if this vector is zero, infinite
    /// or NaN.
    #[must_use]
    pub fn normalize(self) -> Option<UnitVector<T, N>> {
        let scale = self.max_norm();
        if !(scale > T::zero() && self.is_finite()) {
            return None;
        }
        let scaled = self / scale;
        Some(UnitVector(scaled / scaled.norm_squared().sqrt()))
    }
}

impl<T: Scalar> Vector<T, 2> {
    /// This vector turned counterclockwise by a quarter turn.
    #[must_use]
    pub fn perp(self) -> Self {
        Self::new([-self.y(), self.x()])
    }

    /// Signed area of the parallelogram of both vectors, positive if `other` is to the left.
    ///
    /// Rounded for floating-point numbers: to decide on which side a point lies, use
    /// [`geom_num::orient2d`].
    #[must_use]
    pub fn perp_dot(self, other: Self) -> T {
        self.x() * other.y() - self.y() * other.x()
    }
}

impl<T: Scalar> Vector<T, 3> {
    /// Cross product: perpendicular to both vectors, following the right-hand rule.
    #[must_use]
    pub fn cross(self, other: Self) -> Self {
        let ([ax, ay, az], [bx, by, bz]) = (self.coords, other.coords);
        Self::new([ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx])
    }
}

impl<T: Scalar, const N: usize> Add for Vector<T, N> {
    type Output = Self;

    #[inline]
    fn add(self, other: Self) -> Self {
        self.zip(other, |a, b| a + b)
    }
}

impl<T: Scalar, const N: usize> Sub for Vector<T, N> {
    type Output = Self;

    #[inline]
    fn sub(self, other: Self) -> Self {
        self.zip(other, |a, b| a - b)
    }
}

impl<T: Scalar, const N: usize> Neg for Vector<T, N> {
    type Output = Self;

    #[inline]
    fn neg(self) -> Self {
        self.map(|x| -x)
    }
}

impl<T: Scalar, const N: usize> Mul<T> for Vector<T, N> {
    type Output = Self;

    #[inline]
    fn mul(self, factor: T) -> Self {
        self.map(|x| x * factor)
    }
}

impl<T: Real, const N: usize> Div<T> for Vector<T, N> {
    type Output = Self;

    #[inline]
    fn div(self, divisor: T) -> Self {
        self.map(|x| x / divisor)
    }
}

impl<T: Scalar, const N: usize> AddAssign for Vector<T, N> {
    #[inline]
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl<T: Scalar, const N: usize> SubAssign for Vector<T, N> {
    #[inline]
    fn sub_assign(&mut self, other: Self) {
        *self = *self - other;
    }
}

impl<T: Scalar, const N: usize> MulAssign<T> for Vector<T, N> {
    #[inline]
    fn mul_assign(&mut self, factor: T) {
        *self = *self * factor;
    }
}

impl<T: Real, const N: usize> DivAssign<T> for Vector<T, N> {
    #[inline]
    fn div_assign(&mut self, divisor: T) {
        *self = *self / divisor;
    }
}

impl<T: Scalar, const N: usize> Sum for Vector<T, N> {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::zero(), Add::add)
    }
}

/// `factor * vector`. Rust does not allow it for every `T` at once.
macro_rules! scalar_times_vector {
    ($($scalar:ty)*) => {$(
        impl<const N: usize> Mul<Vector<$scalar, N>> for $scalar {
            type Output = Vector<$scalar, N>;

            #[inline]
            fn mul(self, v: Vector<$scalar, N>) -> Vector<$scalar, N> {
                v * self
            }
        }
    )*};
}
scalar_times_vector!(i32 i64 f32 f64);

/// Vector of length 1: a direction. Obtained from [`Vector::normalize`].
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(transparent)]
pub struct UnitVector<T, const N: usize>(Vector<T, N>);

/// 2D direction.
pub type UnitVector2<T> = UnitVector<T, 2>;
/// 3D direction.
pub type UnitVector3<T> = UnitVector<T, 3>;
/// Normal of a surface. It does not transform like other vectors: see
/// [`Affine::apply_normal`](crate::Affine::apply_normal).
pub type Normal3<T> = UnitVector3<T>;

impl<T: Scalar, const N: usize> UnitVector<T, N> {
    /// Direction of a coordinate axis, or `None` if `i` is not less than N.
    #[must_use]
    pub fn axis(i: usize) -> Option<Self> {
        (i < N).then(|| {
            let mut v = Vector::zero();
            v[i] = T::one();
            Self(v)
        })
    }

    /// The vector.
    #[inline]
    #[must_use]
    pub const fn into_vector(self) -> Vector<T, N> {
        self.0
    }

    /// Dot product with a vector: its length along this direction.
    #[inline]
    #[must_use]
    pub fn dot(self, v: Vector<T, N>) -> T {
        self.0.dot(v)
    }
}

impl<T: Real, const N: usize> UnitVector<T, N> {
    /// Wraps a vector whose length is known to be 1. Checked in debug builds only.
    #[must_use]
    pub fn new_unchecked(v: Vector<T, N>) -> Self {
        let error = (v.norm_squared() - T::one()).abs();
        debug_assert!(error <= T::DEFAULT_RELATIVE_TOLERANCE, "not a unit vector");
        Self(v)
    }
}

impl<T, const N: usize> From<UnitVector<T, N>> for Vector<T, N> {
    fn from(v: UnitVector<T, N>) -> Self {
        v.0
    }
}

impl<T: Scalar, const N: usize> Neg for UnitVector<T, N> {
    type Output = Self;

    fn neg(self) -> Self {
        Self(-self.0)
    }
}

impl<T: Scalar, const N: usize> Mul<T> for UnitVector<T, N> {
    type Output = Vector<T, N>;

    fn mul(self, length: T) -> Vector<T, N> {
        self.0 * length
    }
}
