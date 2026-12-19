// SPDX-License-Identifier: MIT OR Apache-2.0
//! Exact geometric predicates.
//!
//! A predicate answers a question on the position of points: left or right of a line, above
//! or below a plane, inside or outside a circle. Computed naively, the answer is wrong for
//! nearly degenerate points, and algorithms then crash or build invalid topology. Here it is
//! always the answer for the exact values of the coordinates, without any tolerance.
//!
//! # Input domain
//!
//! The answer is exact for coordinates that are zero or have a magnitude in this range:
//!
//! | Type | [`orient2d`] | [`orient3d`] | [`incircle`] |
//! |---|---|---|---|
//! | `f64` | 2⁻⁴⁸⁵ to 2⁵¹⁰ | 2⁻³⁰⁶ to 2³³⁹ | 2⁻²¹⁶ to 2²⁵³ |
//! | `f32` | all finite values | all finite values | all finite values |
//! | `i64` | up to 2⁶² | up to 2⁵³ | up to 2⁵³ |
//! | `i32` | all values | all values | all values |
//!
//! Even the narrowest `f64` range, about 10⁻⁶⁵ to 10⁷⁶, covers any real-world coordinate.
//!
//! - The functions of this module check the domain and return `None` outside it.
//! - The `*_unchecked` methods of [`ExactPredicates`] skip this check, for algorithms that
//!   validated the coordinates once with [`ExactPredicates::is_in_domain`]. The domain
//!   applies to each coordinate separately, so inputs validated separately can be mixed.
//!
//! # Method
//!
//! A floating-point filter settles almost every call (Shewchuk, 1997). Otherwise the
//! determinant is computed exactly, first from rounded coordinate differences with an error
//! bound, then from exact ones if that is not enough. No allocation takes place, but exact
//! [`incircle`] uses about 30 KB of stack: keep it in mind on embedded targets.
//!
//! The target must compute `f64` operations in IEEE 754 double precision. This excludes
//! 32-bit x86 without SSE2.

pub(crate) mod float;

use core::cmp::Ordering;

use crate::Scalar;

/// Turn made by three points `a`, `b`, `c` of the plane, with the y axis pointing up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Orientation {
    /// Left turn: `c` is to the left of the line from `a` to `b`.
    CounterClockwise,
    /// Right turn: `c` is to the right of the line from `a` to `b`.
    Clockwise,
    /// The points are on one line, or some are equal.
    Collinear,
}

/// Position of a point `d` relative to the plane through `a`, `b`, `c`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaneSide {
    /// `d` sees `a`, `b`, `c` in counterclockwise order.
    Above,
    /// `d` sees `a`, `b`, `c` in clockwise order.
    Below,
    /// The four points are coplanar, or `a`, `b`, `c` are collinear.
    On,
}

/// Position of a point `d` relative to the circle through `a`, `b`, `c`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CircleSide {
    /// `d` is inside the circle.
    Inside,
    /// `d` is outside the circle.
    Outside,
    /// The determinant is zero: the four points are on one circle or one line, or two of
    /// `a`, `b`, `c` are equal (they then define no circle).
    On,
}

impl Orientation {
    /// Orientation of the same points in the opposite order.
    #[must_use]
    pub fn reversed(self) -> Self {
        match self {
            Self::CounterClockwise => Self::Clockwise,
            Self::Clockwise => Self::CounterClockwise,
            Self::Collinear => Self::Collinear,
        }
    }

    fn from_sign(sign: Ordering) -> Self {
        match sign {
            Ordering::Greater => Self::CounterClockwise,
            Ordering::Less => Self::Clockwise,
            Ordering::Equal => Self::Collinear,
        }
    }
}

impl PlaneSide {
    fn from_sign(sign: Ordering) -> Self {
        match sign {
            Ordering::Greater => Self::Below,
            Ordering::Less => Self::Above,
            Ordering::Equal => Self::On,
        }
    }
}

impl CircleSide {
    fn from_sign(sign: Ordering) -> Self {
        match sign {
            Ordering::Greater => Self::Inside,
            Ordering::Less => Self::Outside,
            Ordering::Equal => Self::On,
        }
    }
}

/// Names a predicate, to query its input domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Predicate {
    /// [`orient2d`]
    Orient2d,
    /// [`orient3d`]
    Orient3d,
    /// [`incircle`]
    Incircle,
}

/// Number types with exact predicates: `i32`, `i64`, `f32`, `f64`.
///
/// The free functions [`orient2d`], [`orient3d`] and [`incircle`] check their input: prefer
/// them unless the coordinates are already validated.
///
/// Calling a `*_unchecked` method with a coordinate outside the
/// [domain](self#input-domain) is memory safe, but the answer may be wrong; debug builds
/// panic.
pub trait ExactPredicates: Scalar {
    /// Whether the coordinate is in the domain where the predicate is exact.
    #[must_use]
    fn is_in_domain(self, predicate: Predicate) -> bool;

    /// [`orient2d`] without the domain check.
    #[must_use]
    fn orient2d_unchecked(a: [Self; 2], b: [Self; 2], c: [Self; 2]) -> Orientation;

    /// [`orient3d`] without the domain check.
    #[must_use]
    fn orient3d_unchecked(a: [Self; 3], b: [Self; 3], c: [Self; 3], d: [Self; 3]) -> PlaneSide;

    /// [`incircle`] without the domain check.
    #[must_use]
    fn incircle_unchecked(a: [Self; 2], b: [Self; 2], c: [Self; 2], d: [Self; 2]) -> CircleSide;
}

#[inline]
fn all_in_domain<T: ExactPredicates, const N: usize, const P: usize>(
    points: [[T; N]; P],
    predicate: Predicate,
) -> bool {
    // `&` rather than `&&`: no branch per coordinate.
    points
        .as_flattened()
        .iter()
        .fold(true, |ok, x| ok & x.is_in_domain(predicate))
}

/// Turn made by `a`, `b`, `c`, or `None` outside the [domain](self#input-domain).
///
/// ```
/// use geom_num::{Orientation, orient2d};
///
/// assert_eq!(orient2d([0, 0], [4, 0], [1, 2]), Some(Orientation::CounterClockwise));
/// // 0.1 + 0.2 is slightly more than 0.3: the points are nearly, but not exactly, aligned.
/// let p = [0.1 + 0.2, 0.3];
/// assert_eq!(orient2d([0.0, 0.0], [1.0, 1.0], p), Some(Orientation::Clockwise));
/// ```
#[inline]
#[must_use]
pub fn orient2d<T: ExactPredicates>(a: [T; 2], b: [T; 2], c: [T; 2]) -> Option<Orientation> {
    all_in_domain([a, b, c], Predicate::Orient2d).then(|| T::orient2d_unchecked(a, b, c))
}

/// Side of the plane through `a`, `b`, `c` where `d` lies, or `None` outside the
/// [domain](self#input-domain).
///
/// ```
/// use geom_num::{PlaneSide, orient3d};
///
/// let (a, b, c) = ([0, 0, 0], [1, 0, 0], [0, 1, 0]);
/// assert_eq!(orient3d(a, b, c, [0, 0, 5]), Some(PlaneSide::Above));
/// assert_eq!(orient3d(a, b, c, [7, 9, 0]), Some(PlaneSide::On));
/// ```
#[inline]
#[must_use]
pub fn orient3d<T: ExactPredicates>(
    a: [T; 3],
    b: [T; 3],
    c: [T; 3],
    d: [T; 3],
) -> Option<PlaneSide> {
    all_in_domain([a, b, c, d], Predicate::Orient3d).then(|| T::orient3d_unchecked(a, b, c, d))
}

/// Position of `d` relative to the circle through `a`, `b`, `c`, or `None` outside the
/// [domain](self#input-domain).
///
/// **`a`, `b`, `c` must be in counterclockwise order.** In clockwise order, `Inside` and
/// `Outside` are swapped. If they are collinear and distinct, the "circle" is their line, and
/// the answer only tells whether `d` is on it. If two of them are equal, the answer is always
/// [`CircleSide::On`], wherever `d` is.
///
/// ```
/// use geom_num::{CircleSide, incircle};
///
/// let (a, b, c) = ([1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]);
/// assert_eq!(incircle(a, b, c, [0.0, 0.0]), Some(CircleSide::Inside));
/// assert_eq!(incircle(a, b, c, [0.0, -1.0]), Some(CircleSide::On));
/// ```
#[inline]
#[must_use]
pub fn incircle<T: ExactPredicates>(
    a: [T; 2],
    b: [T; 2],
    c: [T; 2],
    d: [T; 2],
) -> Option<CircleSide> {
    all_in_domain([a, b, c, d], Predicate::Incircle).then(|| T::incircle_unchecked(a, b, c, d))
}

/// Implements the predicates whose coordinates convert to `f64` without rounding.
macro_rules! through_f64 {
    ($to_f64:expr) => {
        #[inline]
        fn orient3d_unchecked(a: [Self; 3], b: [Self; 3], c: [Self; 3], d: [Self; 3]) -> PlaneSide {
            debug_assert!(all_in_domain([a, b, c, d], Predicate::Orient3d));
            let [a, b, c, d] = [a, b, c, d].map(|p| p.map($to_f64));
            PlaneSide::from_sign(float::orient3d(a, b, c, d))
        }

        #[inline]
        fn incircle_unchecked(
            a: [Self; 2],
            b: [Self; 2],
            c: [Self; 2],
            d: [Self; 2],
        ) -> CircleSide {
            debug_assert!(all_in_domain([a, b, c, d], Predicate::Incircle));
            let [a, b, c, d] = [a, b, c, d].map(|p| p.map($to_f64));
            CircleSide::from_sign(float::incircle(a, b, c, d))
        }
    };
}

impl ExactPredicates for f64 {
    #[inline]
    fn is_in_domain(self, predicate: Predicate) -> bool {
        let (min, max) = float::domain(predicate);
        let magnitude = self.abs();
        // False for NaN.
        ((magnitude >= min) & (magnitude <= max)) | (magnitude == 0.0)
    }

    #[inline]
    fn orient2d_unchecked(a: [Self; 2], b: [Self; 2], c: [Self; 2]) -> Orientation {
        debug_assert!(all_in_domain([a, b, c], Predicate::Orient2d));
        Orientation::from_sign(float::orient2d(a, b, c))
    }

    through_f64!(core::convert::identity);
}

impl ExactPredicates for f32 {
    /// Every finite `f32` is in the `f64` domain, subnormal numbers included.
    #[inline]
    fn is_in_domain(self, _: Predicate) -> bool {
        self.is_finite()
    }

    #[inline]
    fn orient2d_unchecked(a: [Self; 2], b: [Self; 2], c: [Self; 2]) -> Orientation {
        debug_assert!(all_in_domain([a, b, c], Predicate::Orient2d));
        let [a, b, c] = [a, b, c].map(|p| p.map(f64::from));
        Orientation::from_sign(float::orient2d(a, b, c))
    }

    through_f64!(f64::from);
}

/// Sign of the orientation determinant of integers up to 2⁶² in magnitude: differences are
/// at most 2⁶³, products at most 2¹²⁶, which `i128` holds.
#[inline]
fn orient2d_i64(a: [i64; 2], b: [i64; 2], c: [i64; 2]) -> Orientation {
    let [a, b, c] = [a, b, c].map(|p| p.map(i128::from));
    let left = (a[0] - c[0]) * (b[1] - c[1]);
    let right = (a[1] - c[1]) * (b[0] - c[0]);
    Orientation::from_sign(left.cmp(&right))
}

/// Exact up to 2⁵³ in magnitude.
#[allow(clippy::cast_precision_loss)]
#[inline]
fn i64_to_f64(x: i64) -> f64 {
    x as f64
}

impl ExactPredicates for i64 {
    #[inline]
    fn is_in_domain(self, predicate: Predicate) -> bool {
        let max = match predicate {
            Predicate::Orient2d => 1 << 62,
            // Integers up to 2⁵³ convert to f64 without rounding.
            Predicate::Orient3d | Predicate::Incircle => 1 << 53,
        };
        self.unsigned_abs() <= max
    }

    #[inline]
    fn orient2d_unchecked(a: [Self; 2], b: [Self; 2], c: [Self; 2]) -> Orientation {
        debug_assert!(all_in_domain([a, b, c], Predicate::Orient2d));
        orient2d_i64(a, b, c)
    }

    through_f64!(i64_to_f64);
}

impl ExactPredicates for i32 {
    #[inline]
    fn is_in_domain(self, _: Predicate) -> bool {
        true
    }

    #[inline]
    fn orient2d_unchecked(a: [Self; 2], b: [Self; 2], c: [Self; 2]) -> Orientation {
        let [a, b, c] = [a, b, c].map(|p| p.map(i64::from));
        orient2d_i64(a, b, c)
    }

    through_f64!(f64::from);
}
