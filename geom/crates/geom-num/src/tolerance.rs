// SPDX-License-Identifier: MIT OR Apache-2.0
//! Explicit tolerances (ADR-006).

use crate::{Error, Real};

/// How far apart two computed values may be and still be considered equal.
///
/// For constructions and for comparing results. The [predicates](crate::predicates) are
/// exact and never take a tolerance.
///
/// The default is relative only, with no absolute part: the crate cannot know the unit of
/// the coordinates. A comparison with zero therefore needs [`Tolerance::absolute`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tolerance<T> {
    abs: T,
    rel: T,
}

impl<T: Real> Tolerance<T> {
    /// Tolerance with an absolute part, in the unit of the values, and a relative part.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidTolerance`] if a part is negative, infinite or NaN.
    pub fn new(abs: T, rel: T) -> Result<Self, Error> {
        if [abs, rel].iter().all(|x| *x >= T::zero() && x.is_finite()) {
            Ok(Self { abs, rel })
        } else {
            Err(Error::InvalidTolerance)
        }
    }

    /// Tolerance in the unit of the values.
    ///
    /// # Errors
    ///
    /// See [`Tolerance::new`].
    pub fn absolute(abs: T) -> Result<Self, Error> {
        Self::new(abs, T::zero())
    }

    /// Tolerance proportional to the largest of the two values.
    ///
    /// # Errors
    ///
    /// See [`Tolerance::new`].
    pub fn relative(rel: T) -> Result<Self, Error> {
        Self::new(T::zero(), rel)
    }

    /// Absolute part.
    #[must_use]
    pub fn abs(&self) -> T {
        self.abs
    }

    /// Relative part.
    #[must_use]
    pub fn rel(&self) -> T {
        self.rel
    }
}

impl<T: Real> Default for Tolerance<T> {
    /// Relative tolerance of 2⁻⁴⁰ (about 10⁻¹²) for `f64`, 2⁻¹⁸ (about 4·10⁻⁶) for `f32`.
    fn default() -> Self {
        Self {
            abs: T::zero(),
            rel: T::DEFAULT_RELATIVE_TOLERANCE,
        }
    }
}

/// Whether |a − b| ≤ max(abs, rel × max(|a|, |b|)).
///
/// An infinity is only equal to itself, and NaN to nothing. This relation is not
/// transitive: do not use it to sort or to group values.
///
/// ```
/// use geom_num::{Tolerance, approx_eq};
///
/// assert!(approx_eq(0.1 + 0.2, 0.3, Tolerance::default()));
/// let millimeter = Tolerance::absolute(0.001)?;
/// assert!(!approx_eq(12.0, 12.002, millimeter));
/// # Ok::<(), geom_num::Error>(())
/// ```
#[must_use]
pub fn approx_eq<T: Real>(a: T, b: T, tolerance: Tolerance<T>) -> bool {
    if a == b {
        return true;
    }
    // Without this test, infinity ≤ rel × infinity would make it equal to any number.
    if !(a.is_finite() && b.is_finite()) {
        return false;
    }
    let within =
        |a: T, b: T, abs: T| (a - b).abs() <= abs.max(tolerance.rel * a.abs().max(b.abs()));
    if (a - b).is_finite() {
        within(a, b, tolerance.abs)
    } else {
        // The difference of two huge numbers overflows, not that of their halves.
        let half = T::one() / (T::one() + T::one());
        within(a * half, b * half, tolerance.abs * half)
    }
}

/// Whether at most `max_ulps` representable values separate `a` and `b`.
///
/// Infinities and NaN are never equal to anything. Useful to test numerical code; for
/// geometry, prefer [`approx_eq`].
#[must_use]
pub fn ulps_eq<T: Real>(a: T, b: T, max_ulps: u64) -> bool {
    a.ulps_between(b).is_some_and(|ulps| ulps <= max_ulps)
}

#[cfg(test)]
mod tests {
    extern crate alloc;
    use alloc::string::ToString;

    use super::*;

    #[test]
    fn rejects_invalid_tolerances() {
        for bad in [-1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(Tolerance::absolute(bad), Err(Error::InvalidTolerance));
            assert_eq!(Tolerance::relative(bad), Err(Error::InvalidTolerance));
        }
        assert!(Error::InvalidTolerance.to_string().contains("finite"));
    }

    #[test]
    fn uses_the_larger_of_both_parts() {
        let tol = Tolerance::new(0.5, 0.1).unwrap();
        assert!(approx_eq(0.0, 0.5, tol)); // Absolute part.
        assert!(approx_eq(100.0, 109.0, tol)); // Relative part.
        assert!(!approx_eq(1.0, 1.75, tol));
        assert!(tol.abs() > tol.rel());
    }

    #[test]
    fn handles_special_values() {
        let tol = Tolerance::new(1.0, 1.0).unwrap();
        assert!(approx_eq(f64::INFINITY, f64::INFINITY, tol));
        assert!(!approx_eq(f64::INFINITY, 1.0, tol));
        assert!(!approx_eq(f64::INFINITY, f64::NEG_INFINITY, tol));
        assert!(!approx_eq(f64::NAN, f64::NAN, tol));
        assert!(!approx_eq(f64::MAX, f64::MIN, tol));
        assert!(approx_eq(0.0, -0.0, Tolerance::default()));
    }

    #[test]
    fn handles_differences_that_overflow() {
        let eq = |abs, rel| approx_eq(f64::MAX, f64::MIN, Tolerance::new(abs, rel).unwrap());
        assert!(eq(0.0, 2.0));
        assert!(!eq(0.0, 1.9));
        assert!(!eq(f64::MAX, 0.0));
    }

    #[test]
    fn counts_ulps() {
        let next = 1.0_f32.next_up();
        assert!(ulps_eq(1.0, next, 1));
        assert!(!ulps_eq(1.0, next, 0));
        assert!(!ulps_eq(f32::NAN, f32::NAN, u64::MAX));
    }
}
