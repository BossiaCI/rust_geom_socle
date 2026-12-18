// SPDX-License-Identifier: MIT OR Apache-2.0
//! Affine and projective transforms (ADR-003).

use core::array;
use core::ops::Mul;

use geom_num::{Float, Real, Scalar};

use crate::{Matrix, Point, UnitQuaternion, UnitVector, Vector};

/// A map of space to itself, for algorithms that accept any kind.
pub trait Transform<T, const N: usize> {
    /// Image of a point, or `None` if it has none: projective transforms send some points
    /// to infinity.
    ///
    /// [`Affine::apply_point`] always has an image, and returns it directly.
    #[must_use]
    fn apply_point(&self, p: Point<T, N>) -> Option<Point<T, N>>;
}

/// Linear map followed by a translation: p ↦ `linear` p + `translation`.
///
/// `(f * g)` applies `g` first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Affine<T, const N: usize> {
    /// Linear part: rotation, scale, shear.
    pub linear: Matrix<T, N, N>,
    /// Image of the origin.
    pub translation: Vector<T, N>,
}

/// 2D affine transform.
pub type Affine2<T> = Affine<T, 2>;
/// 3D affine transform.
pub type Affine3<T> = Affine<T, 3>;

impl<T: Scalar, const N: usize> Affine<T, N> {
    /// Transform p ↦ `linear` p + `translation`.
    pub const fn new(linear: Matrix<T, N, N>, translation: Vector<T, N>) -> Self {
        Self {
            linear,
            translation,
        }
    }

    /// Transform that changes nothing.
    #[must_use]
    pub fn identity() -> Self {
        Self::from_translation(Vector::zero())
    }

    /// Translation.
    #[must_use]
    pub fn from_translation(translation: Vector<T, N>) -> Self {
        Self::new(Matrix::identity(), translation)
    }

    /// Linear transform: the origin does not move.
    #[must_use]
    pub fn from_linear(linear: Matrix<T, N, N>) -> Self {
        Self::new(linear, Vector::zero())
    }

    /// Scale by a factor per axis, from the origin.
    #[must_use]
    pub fn from_scale(factors: Vector<T, N>) -> Self {
        Self::from_linear(Matrix::from_diagonal(factors))
    }

    /// This transform applied around `center` instead of the origin.
    #[must_use]
    pub fn around(self, center: Point<T, N>) -> Self {
        let c = center.to_vector();
        Self::from_translation(c) * self * Self::from_translation(-c)
    }

    /// Image of a point.
    #[inline]
    #[must_use]
    pub fn apply_point(&self, p: Point<T, N>) -> Point<T, N> {
        Point::new((self.linear * p.to_vector() + self.translation).to_array())
    }

    /// Image of a vector. The translation has no effect on it.
    #[inline]
    #[must_use]
    pub fn apply_vector(&self, v: Vector<T, N>) -> Vector<T, N> {
        self.linear * v
    }
}

impl<T: Real, const N: usize> Affine<T, N> {
    /// Inverse transform, under the conditions of [`Matrix::inverse`].
    #[must_use]
    pub fn inverse(&self) -> Option<Self> {
        let linear = self.linear.inverse()?;
        let translation = -(linear * self.translation);
        translation
            .is_finite()
            .then(|| Self::new(linear, translation))
    }
}

impl<T: Float, const N: usize> Affine<T, N> {
    /// Image of the normal of a surface: perpendicular to the image of the surface, on the
    /// same side. [`Affine::apply_vector`] would tilt it when the scale is not uniform.
    ///
    /// `None` if the linear part is not invertible. Inverts the matrix on each call.
    #[must_use]
    pub fn apply_normal(&self, normal: UnitVector<T, N>) -> Option<UnitVector<T, N>> {
        let inverse = self.linear.inverse()?;
        // Only the direction matters: elements of at most 1 do not overflow.
        let scale = inverse.max_norm();
        (inverse.map(|x| x / scale).transpose() * normal.into_vector()).normalize()
    }
}

impl<T: Float> Affine<T, 2> {
    /// Rotation around the origin, counterclockwise.
    #[must_use]
    pub fn rotation(angle: T) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self::from_linear(Matrix::from_columns([[cos, sin], [-sin, cos]]))
    }
}

impl<T: Real> From<UnitQuaternion<T>> for Affine<T, 3> {
    fn from(rotation: UnitQuaternion<T>) -> Self {
        Self::from_linear(rotation.to_matrix())
    }
}

impl<T: Scalar, const N: usize> Mul for Affine<T, N> {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        Self::new(
            self.linear * other.linear,
            self.linear * other.translation + self.translation,
        )
    }
}

impl<T: Scalar, const N: usize> Transform<T, N> for Affine<T, N> {
    fn apply_point(&self, p: Point<T, N>) -> Option<Point<T, N>> {
        Some(Self::apply_point(self, p))
    }
}

/// Projective transform, such as a perspective: a matrix of size M = N + 1 applied to
/// homogeneous coordinates (p, 1), followed by a division by the last one.
///
/// M must be written in the type until Rust can compute N + 1. A wrong value does not
/// compile:
///
/// ```compile_fail
/// # use geom_linalg::{Matrix, Projective};
/// let p = Projective::<f64, 3, 5>::from_matrix(Matrix::identity());
/// ```
///
/// Two matrices that differ by a factor are the same transform, but are not `==`.
/// `(f * g)` applies `g` first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projective<T, const N: usize, const M: usize> {
    matrix: Matrix<T, M, M>,
}

/// 2D projective transform (homography).
pub type Projective2<T> = Projective<T, 2, 3>;
/// 3D projective transform.
pub type Projective3<T> = Projective<T, 3, 4>;

impl<T: Scalar, const N: usize, const M: usize> Projective<T, N, M> {
    /// Transform of this matrix.
    #[must_use]
    pub const fn from_matrix(matrix: Matrix<T, M, M>) -> Self {
        const { assert!(M == N + 1, "M must be N + 1") };
        Self { matrix }
    }

    /// The matrix.
    #[must_use]
    pub const fn matrix(&self) -> &Matrix<T, M, M> {
        &self.matrix
    }

    /// Transform that changes nothing.
    #[must_use]
    pub fn identity() -> Self {
        Self::from_matrix(Matrix::identity())
    }

    /// Product of the matrix by (v, last), as its first N coordinates and the last one.
    fn apply_homogeneous(&self, v: Vector<T, N>, last: T) -> (Vector<T, N>, T) {
        let image = self.matrix * Vector::new(array::from_fn(|i| if i < N { v[i] } else { last }));
        (Vector::new(array::from_fn(|i| image[i])), image[N])
    }
}

impl<T: Real, const N: usize, const M: usize> Projective<T, N, M> {
    /// Image of a point, or `None` if it goes to infinity or overflows.
    ///
    /// For a camera, points behind it have an image too: discard them beforehand.
    #[must_use]
    pub fn apply_point(&self, p: Point<T, N>) -> Option<Point<T, N>> {
        let (image, w) = self.apply_homogeneous(p.to_vector(), T::one());
        let image = Point::new((image / w).to_array());
        // An infinite w would give a false zero. A zero w gives an infinity or NaN, except in
        // dimension 0.
        (image.is_finite() && w.is_finite() && w != T::zero()).then_some(image)
    }

    /// Image of a small displacement `v` at the point `p`: the differential of the
    /// transform. `None` if the image of `p` is at infinity or on overflow.
    ///
    /// Unlike for an [`Affine`], it depends on the point: far objects look smaller.
    #[must_use]
    pub fn apply_vector_at(&self, p: Point<T, N>, v: Vector<T, N>) -> Option<Vector<T, N>> {
        let image = self.apply_point(p)?.to_vector();
        let (_, w) = self.apply_homogeneous(p.to_vector(), T::one());
        let (dv, dw) = self.apply_homogeneous(v, T::zero());
        // Derivative of the quotient: (u / w)' = (u' − (u / w) w') / w.
        let result = (dv - image * dw) / w;
        result.is_finite().then_some(result)
    }

    /// Inverse transform, under the conditions of [`Matrix::inverse`].
    #[must_use]
    pub fn inverse(&self) -> Option<Self> {
        self.matrix.inverse().map(Self::from_matrix)
    }
}

impl<T: Scalar, const N: usize, const M: usize> From<Affine<T, N>> for Projective<T, N, M> {
    fn from(f: Affine<T, N>) -> Self {
        Self::from_matrix(Matrix::from_fn(|r, c| match (r < N, c < N) {
            (true, true) => f.linear[(r, c)],
            (true, false) => f.translation[r],
            (false, true) => T::zero(),
            (false, false) => T::one(),
        }))
    }
}

impl<T: Scalar, const N: usize, const M: usize> Mul for Projective<T, N, M> {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        Self::from_matrix(self.matrix * other.matrix)
    }
}

impl<T: Real, const N: usize, const M: usize> Transform<T, N> for Projective<T, N, M> {
    fn apply_point(&self, p: Point<T, N>) -> Option<Point<T, N>> {
        Self::apply_point(self, p)
    }
}
