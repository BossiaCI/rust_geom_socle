// SPDX-License-Identifier: MIT OR Apache-2.0
//! Hierarchy of number types (ADR-002): `Scalar` ⊂ `Real` ⊂ `Float`.

use core::cmp::Ordering;
use core::fmt::Debug;
use core::ops::{Add, Div, Mul, Neg, Sub};

use num_traits::{One, Zero};

use crate::ExactPredicates;

/// A number with `+`, `−`, `×` and an order: `i32`, `i64`, `f32`, `f64`.
///
/// Integer overflow follows the rules of Rust: panic in debug builds, wrapping otherwise.
/// The [predicates](crate::predicates) are not affected: they compute in wider types.
pub trait Scalar:
    Copy
    + PartialOrd
    + Debug
    + Zero
    + One
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Neg<Output = Self>
    + 'static
{
}

impl Scalar for i32 {}
impl Scalar for i64 {}
impl Scalar for f32 {}
impl Scalar for f64 {}

/// A [`Scalar`] with division: `f32`, `f64`. Available without `std` and `libm`.
pub trait Real: Scalar + Div<Output = Self> {
    /// Relative part of the default [`Tolerance`](crate::Tolerance).
    const DEFAULT_RELATIVE_TOLERANCE: Self;

    /// Distance between 1 and the next representable value.
    const EPSILON: Self;

    /// Smallest positive number with full precision. Below it, results lose digits.
    const MIN_POSITIVE: Self;

    /// Nearest representable value.
    #[must_use]
    fn from_f64(value: f64) -> Self;

    /// Exact conversion.
    #[must_use]
    fn to_f64(self) -> f64;

    /// Absolute value.
    #[must_use]
    fn abs(self) -> Self;

    /// Smallest of two values; if one is NaN, the other one.
    #[must_use]
    fn min(self, other: Self) -> Self;

    /// Largest of two values; if one is NaN, the other one.
    #[must_use]
    fn max(self, other: Self) -> Self;

    /// Whether the value is neither infinite nor NaN.
    #[must_use]
    fn is_finite(self) -> bool;

    /// Number of representable values between two finite numbers (0 if they are equal, 1 if
    /// they are neighbors). `None` if one of them is infinite or NaN.
    #[must_use]
    fn ulps_between(self, other: Self) -> Option<u64>;

    /// Smallest representable value more than this one.
    #[must_use]
    fn next_up(self) -> Self;

    /// Largest representable value less than this one.
    #[must_use]
    fn next_down(self) -> Self;

    /// Point where the line through `a` and `b` crosses the one through `c` and `d`.
    ///
    /// The error is a few ulps of the largest coordinate among `a`, `b` and the result, even if
    /// the lines are nearly parallel. The result has no meaning if they are exactly parallel, or if a
    /// coordinate is outside the [domain](crate::orient2d) of `orient2d`.
    #[must_use]
    fn line_crossing(a: [Self; 2], b: [Self; 2], c: [Self; 2], d: [Self; 2]) -> [Self; 2];

    /// Center of the circle through three points.
    ///
    /// The error is a few ulps of the largest coordinate among `a` and the result, even if the
    /// points are nearly on a line. The result may then be infinite. It has no meaning if they
    /// are exactly on a line, or if a coordinate is outside the [domain](crate::incircle) of
    /// `incircle`.
    #[must_use]
    fn circle_center(a: [Self; 2], b: [Self; 2], c: [Self; 2]) -> [Self; 2];

    /// Compares the distances from `p` to `a` and from `p` to `b`: `Less` if `a` is closer.
    ///
    /// Exact if all coordinates are in the [domain](crate::orient2d) of `orient2d`.
    #[must_use]
    fn compare_distances(p: [Self; 2], a: [Self; 2], b: [Self; 2]) -> Ordering;
}

macro_rules! impl_real {
    ($float:ident, $bits:ident, $tolerance:expr) => {
        impl Real for $float {
            const DEFAULT_RELATIVE_TOLERANCE: Self = $tolerance;
            const EPSILON: Self = $float::EPSILON;
            const MIN_POSITIVE: Self = $float::MIN_POSITIVE;

            #[inline]
            #[allow(clippy::cast_possible_truncation, trivial_numeric_casts)] // Rounds for f32.
            fn from_f64(value: f64) -> Self {
                value as $float
            }

            #[inline]
            fn to_f64(self) -> f64 {
                self.into()
            }

            #[inline]
            fn abs(self) -> Self {
                $float::abs(self)
            }

            #[inline]
            fn min(self, other: Self) -> Self {
                $float::min(self, other)
            }

            #[inline]
            fn max(self, other: Self) -> Self {
                $float::max(self, other)
            }

            #[inline]
            fn is_finite(self) -> bool {
                $float::is_finite(self)
            }

            fn ulps_between(self, other: Self) -> Option<u64> {
                if !(self.is_finite() && other.is_finite()) {
                    return None;
                }
                // The bits of |x| count the representable values between 0 and |x|.
                let (a, b) = (self.abs().to_bits(), other.abs().to_bits());
                let ulps = if self.is_sign_negative() == other.is_sign_negative() {
                    a.abs_diff(b)
                } else {
                    a + b
                };
                Some($bits::into(ulps))
            }

            #[inline]
            fn next_up(self) -> Self {
                $float::next_up(self)
            }

            #[inline]
            fn next_down(self) -> Self {
                $float::next_down(self)
            }

            #[allow(clippy::cast_possible_truncation, trivial_numeric_casts)] // Rounds for f32.
            fn line_crossing(a: [Self; 2], b: [Self; 2], c: [Self; 2], d: [Self; 2]) -> [Self; 2] {
                let points = [a, b, c, d].map(|p| p.map(f64::from));
                crate::predicates::float::line_crossing(points).map(|x| x as $float)
            }

            fn circle_center(a: [Self; 2], b: [Self; 2], c: [Self; 2]) -> [Self; 2] {
                let points = [a, b, c].map(|p| p.map(f64::from));
                crate::predicates::float::circle_center(points).map(Self::from_f64)
            }

            fn compare_distances(p: [Self; 2], a: [Self; 2], b: [Self; 2]) -> Ordering {
                let [p, a, b] = [p, a, b].map(|p| p.map(f64::from));
                crate::predicates::float::compare_distances(p, a, b)
            }
        }
    };
}

// 2⁻¹⁸ and 2⁻⁴⁰: about 6 and 12 significant decimal digits (ADR-006).
impl_real!(f32, u32, 1.0 / 262_144.0);
impl_real!(f64, u64, 1.0 / 1_099_511_627_776.0);

/// A [`Real`] with square root and trigonometry: `f32`, `f64`, with the `std` or `libm`
/// feature. Angles are in radians.
#[allow(missing_docs)] // The functions have their usual mathematical meaning.
pub trait Float: Real {
    const PI: Self;

    #[must_use]
    fn sqrt(self) -> Self;
    #[must_use]
    fn hypot(self, other: Self) -> Self;
    #[must_use]
    fn sin(self) -> Self;
    #[must_use]
    fn cos(self) -> Self;
    #[must_use]
    fn sin_cos(self) -> (Self, Self);
    #[must_use]
    fn tan(self) -> Self;
    #[must_use]
    fn asin(self) -> Self;
    #[must_use]
    fn acos(self) -> Self;
    #[must_use]
    fn atan(self) -> Self;

    /// Angle of the vector `(x, self)`, in `[-π, π]`.
    #[must_use]
    fn atan2(self, x: Self) -> Self;

    #[must_use]
    fn exp(self) -> Self;
    #[must_use]
    fn ln(self) -> Self;
    #[must_use]
    fn sinh(self) -> Self;
    #[must_use]
    fn cosh(self) -> Self;
    #[must_use]
    fn tanh(self) -> Self;
    #[must_use]
    fn asinh(self) -> Self;
    #[must_use]
    fn atanh(self) -> Self;
    #[must_use]
    fn cbrt(self) -> Self;
    #[must_use]
    fn floor(self) -> Self;
    #[must_use]
    fn ceil(self) -> Self;

    /// Nearest integer; halfway cases are rounded away from zero.
    #[must_use]
    fn round(self) -> Self;
}

#[cfg(any(feature = "std", feature = "libm"))]
macro_rules! impl_float {
    ($float:ident, $($unary:ident)*) => {
        impl Float for $float {
            const PI: Self = core::$float::consts::PI;

            $(
                #[inline]
                fn $unary(self) -> Self {
                    num_traits::Float::$unary(self)
                }
            )*

            #[inline]
            fn hypot(self, other: Self) -> Self {
                num_traits::Float::hypot(self, other)
            }

            #[inline]
            fn sin_cos(self) -> (Self, Self) {
                num_traits::Float::sin_cos(self)
            }

            #[inline]
            fn atan2(self, x: Self) -> Self {
                num_traits::Float::atan2(self, x)
            }
        }
    };
}

#[cfg(any(feature = "std", feature = "libm"))]
impl_float!(f32, sqrt sin cos tan asin acos atan exp ln sinh cosh tanh asinh atanh cbrt floor ceil round);
#[cfg(any(feature = "std", feature = "libm"))]
impl_float!(f64, sqrt sin cos tan asin acos atan exp ln sinh cosh tanh asinh atanh cbrt floor ceil round);

/// Bounds of most floating-point algorithms, under one name (ADR-012).
pub trait GeomFloat: Float + ExactPredicates {}

impl<T: Float + ExactPredicates> GeomFloat for T {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ulps_count_representable_values() {
        assert_eq!(1.0_f64.ulps_between(1.0), Some(0));
        assert_eq!(1.0_f64.ulps_between(1.0_f64.next_up()), Some(1));
        assert_eq!(0.0_f64.ulps_between(-0.0), Some(0));
        let tiny = f32::from_bits(1);
        assert_eq!(tiny.ulps_between(-tiny), Some(2));
        // The widest gap fits: no overflow.
        assert!(f64::MAX.ulps_between(f64::MIN).is_some());
        assert!(f32::MAX.ulps_between(f32::MIN).is_some());
        assert_eq!(f64::INFINITY.ulps_between(f64::INFINITY), None);
        assert_eq!(f64::NAN.ulps_between(1.0), None);
    }

    #[test]
    fn min_and_max_ignore_nan() {
        fn check<T: Real>(nan: T) {
            let one = T::one();
            assert!(Real::min(nan, one) == one && Real::max(one, nan) == one);
            assert!(Real::min(-one, one) == -one && Real::max(-one, one) == one);
            assert!(Real::abs(-one) == one);
            assert!(!Real::is_finite(nan) && Real::is_finite(one));
        }
        check(f32::NAN);
        check(f64::NAN);
    }

    #[cfg(any(feature = "std", feature = "libm"))]
    #[test]
    fn floats_compute() {
        use crate::{Tolerance, approx_eq};

        fn check<T: GeomFloat>() {
            let t = |x| T::from_f64(x);
            let close = |a: T, b: f64| {
                let tol = Tolerance::absolute(T::EPSILON * t(8.0)).unwrap();
                assert!(approx_eq(a, t(b), tol), "{a:?} != {b}");
            };
            close(t(2.0).sqrt(), core::f64::consts::SQRT_2);
            close(t(3.0).hypot(t(4.0)), 5.0);
            close((T::PI / t(6.0)).sin(), 0.5);
            close((T::PI / t(3.0)).cos(), 0.5);
            close((T::PI / t(4.0)).tan(), 1.0);
            let (s, c) = (T::PI / t(2.0)).sin_cos();
            close(s, 1.0);
            close(c, 0.0);
            close(t(1.0).asin(), core::f64::consts::FRAC_PI_2);
            close(t(0.0).acos(), core::f64::consts::FRAC_PI_2);
            close(t(1.0).atan(), core::f64::consts::FRAC_PI_4);
            close(t(1.0).atan2(t(-1.0)), 3.0 * core::f64::consts::FRAC_PI_4);
            close(t(-1.5).floor(), -2.0);
            close(t(-1.5).ceil(), -1.0);
            close(t(-1.5).round(), -2.0);
            assert!((t(0.5).to_f64() - 0.5).abs() <= 0.0);
        }
        check::<f32>();
        check::<f64>();
    }
}
