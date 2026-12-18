// SPDX-License-Identifier: MIT OR Apache-2.0
//! Quaternions and 3D rotations.

use core::ops::{Add, Mul, Neg, Sub};

use geom_num::{Float, Real, Scalar};

use crate::{Matrix3, UnitVector3, Vector3, Vector4};

/// Quaternion w + x i + y j + z k.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Quaternion<T> {
    /// Real part.
    pub w: T,
    /// Factor of i.
    pub x: T,
    /// Factor of j.
    pub y: T,
    /// Factor of k.
    pub z: T,
}

impl<T> Quaternion<T> {
    /// Quaternion w + x i + y j + z k.
    pub const fn new(w: T, x: T, y: T, z: T) -> Self {
        Self { w, x, y, z }
    }
}

impl<T: Scalar> Quaternion<T> {
    /// Imaginary part.
    #[must_use]
    pub const fn vector(self) -> Vector3<T> {
        Vector3::new([self.x, self.y, self.z])
    }

    const fn to_vector4(self) -> Vector4<T> {
        Vector4::new([self.w, self.x, self.y, self.z])
    }

    const fn from_vector4(v: Vector4<T>) -> Self {
        let [w, x, y, z] = v.to_array();
        Self { w, x, y, z }
    }

    /// w − x i − y j − z k.
    #[must_use]
    pub fn conjugate(self) -> Self {
        Self::new(self.w, -self.x, -self.y, -self.z)
    }

    /// Dot product, as vectors of dimension 4.
    #[must_use]
    pub fn dot(self, other: Self) -> T {
        self.to_vector4().dot(other.to_vector4())
    }
}

impl<T: Float> Quaternion<T> {
    /// Length, as a vector of dimension 4.
    #[must_use]
    pub fn norm(self) -> T {
        self.to_vector4().norm()
    }

    /// Rotation described by this quaternion whatever its length, or `None` if it is zero,
    /// infinite or NaN.
    #[must_use]
    pub fn normalize(self) -> Option<UnitQuaternion<T>> {
        let unit = self.to_vector4().normalize()?;
        Some(UnitQuaternion(Self::from_vector4(unit.into_vector())))
    }
}

impl<T: Scalar> Add for Quaternion<T> {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::from_vector4(self.to_vector4() + other.to_vector4())
    }
}

impl<T: Scalar> Sub for Quaternion<T> {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::from_vector4(self.to_vector4() - other.to_vector4())
    }
}

impl<T: Scalar> Neg for Quaternion<T> {
    type Output = Self;

    fn neg(self) -> Self {
        Self::from_vector4(-self.to_vector4())
    }
}

impl<T: Scalar> Mul<T> for Quaternion<T> {
    type Output = Self;

    fn mul(self, factor: T) -> Self {
        Self::from_vector4(self.to_vector4() * factor)
    }
}

/// Hamilton product. Not commutative.
impl<T: Scalar> Mul for Quaternion<T> {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        let (a, b) = (self.vector(), other.vector());
        let [x, y, z] = (b * self.w + a * other.w + a.cross(b)).to_array();
        Self::new(self.w * other.w - a.dot(b), x, y, z)
    }
}

/// Rotation of 3D space, as a quaternion of length 1.
///
/// `(p * q)` applies `q` first. `q` and `−q` are the same rotation, but are not `==`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitQuaternion<T>(Quaternion<T>);

impl<T: Scalar> UnitQuaternion<T> {
    /// Rotation that changes nothing.
    #[must_use]
    pub fn identity() -> Self {
        let zero = T::zero();
        Self(Quaternion::new(T::one(), zero, zero, zero))
    }

    /// The quaternion.
    #[must_use]
    pub const fn into_quaternion(self) -> Quaternion<T> {
        self.0
    }

    /// Opposite rotation.
    #[must_use]
    pub fn inverse(self) -> Self {
        Self(self.0.conjugate())
    }
}

impl<T: Real> UnitQuaternion<T> {
    /// Rotates a vector.
    #[must_use]
    pub fn rotate(self, v: Vector3<T>) -> Vector3<T> {
        // v + 2 w (a × v) + 2 a × (a × v), doubled last: if the result does not overflow, the
        // terms do not either.
        let axis = self.0.vector();
        let t = axis.cross(v);
        let half = v / (T::one() + T::one()) + t * self.0.w + axis.cross(t);
        half + half
    }

    /// Matrix of the rotation.
    #[must_use]
    pub fn to_matrix(self) -> Matrix3<T> {
        let [x, y, z] = [0, 1, 2].map(|i| {
            let mut axis = Vector3::zero();
            axis[i] = T::one();
            self.rotate(axis).to_array()
        });
        Matrix3::from_columns([x, y, z])
    }
}

impl<T: Float> UnitQuaternion<T> {
    /// Rotation around an axis, counterclockwise when the axis points to the viewer. `None`
    /// if the angle is infinite or NaN.
    #[must_use]
    pub fn from_axis_angle(axis: UnitVector3<T>, angle: T) -> Option<Self> {
        if !angle.is_finite() {
            return None;
        }
        let (sin, cos) = (angle / T::from_f64(2.0)).sin_cos();
        let [x, y, z] = (axis * sin).to_array();
        Some(Self(Quaternion::new(cos, x, y, z)))
    }

    /// Axis, and angle between 0 and π. `None` for the identity, which has no axis.
    #[must_use]
    pub fn to_axis_angle(self) -> Option<(UnitVector3<T>, T)> {
        // q and −q are the same rotation: take the one whose angle is at most π.
        let q = if self.0.w < T::zero() {
            -self.0
        } else {
            self.0
        };
        let axis = q.vector().normalize()?;
        Some((axis, T::from_f64(2.0) * q.vector().norm().atan2(q.w)))
    }

    /// Rotation of this matrix, or `None` if it is not a rotation matrix: columns of length
    /// 1, perpendicular, and right-handed. Errors up to √ε (about 10⁻⁸ for `f64`) are
    /// accepted.
    #[must_use]
    pub fn from_matrix(m: &Matrix3<T>) -> Option<Self> {
        let error = (m.transpose() * *m - Matrix3::identity()).max_norm();
        // `max_norm` ignores NaN, hence the first test.
        if !m.is_finite() || error > T::EPSILON.sqrt() || m.determinant() < T::zero() {
            return None;
        }
        // Shepperd's method: start from the largest component, to divide by a number that is
        // never small.
        let [xx, yy, zz] = m.diagonal().to_array();
        let one = T::one();
        // Each candidate is the quaternion times four times one of its components.
        let candidates = [
            Quaternion::new(
                one + xx + yy + zz,
                m[(2, 1)] - m[(1, 2)],
                m[(0, 2)] - m[(2, 0)],
                m[(1, 0)] - m[(0, 1)],
            ),
            Quaternion::new(
                m[(2, 1)] - m[(1, 2)],
                one + xx - yy - zz,
                m[(0, 1)] + m[(1, 0)],
                m[(0, 2)] + m[(2, 0)],
            ),
            Quaternion::new(
                m[(0, 2)] - m[(2, 0)],
                m[(0, 1)] + m[(1, 0)],
                one - xx + yy - zz,
                m[(1, 2)] + m[(2, 1)],
            ),
            Quaternion::new(
                m[(1, 0)] - m[(0, 1)],
                m[(0, 2)] + m[(2, 0)],
                m[(1, 2)] + m[(2, 1)],
                one - xx - yy + zz,
            ),
        ];
        let [first, rest @ ..] = candidates;
        rest.into_iter()
            .fold(
                first,
                |best, q| if q.norm() > best.norm() { q } else { best },
            )
            .normalize()
    }

    /// Rotation at a fraction `t` of the way to `other`, at constant speed and by the
    /// shortest path: `self` for 0, `other` (or its opposite, the same rotation) for 1.
    ///
    /// If the rotations are half a turn apart, both ways are as short: one is chosen.
    #[must_use]
    pub fn slerp(self, other: Self, t: T) -> Self {
        let (a, mut b) = (self.0, other.0);
        if a.dot(b) < T::zero() {
            b = -b;
        }
        // Accurate for all angles, unlike the arc cosine of the dot product.
        let angle = T::from_f64(2.0) * (b - a).norm().atan2((b + a).norm());
        let sin = angle.sin();
        let s = T::one() - t;
        let (from, to) = if sin > T::EPSILON {
            ((s * angle).sin() / sin, (t * angle).sin() / sin)
        } else {
            (s, t) // Nearly equal rotations: the arc is a straight line.
        };
        (a * from + b * to).normalize().unwrap_or(self)
    }
}

/// Composition: applies the right rotation first.
impl<T: Float> Mul for UnitQuaternion<T> {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        let q = self.0 * other.0;
        // One Newton step brings the length back to 1: errors do not build up over long
        // chains of products.
        Self(q * ((T::from_f64(3.0) - q.dot(q)) / T::from_f64(2.0)))
    }
}
