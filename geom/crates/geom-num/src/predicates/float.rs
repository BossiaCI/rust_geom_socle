// SPDX-License-Identifier: MIT OR Apache-2.0
//! Predicates on `f64`, as the sign of a determinant.
//!
//! Each one has three stages:
//!
//! - A: determinant in floating point, with Shewchuk's bound on its error;
//! - B: exact determinant of the rounded coordinate differences, with a smaller bound;
//! - C: exact determinant of the exact differences, when B cannot decide.
//!
//! B is enough when the differences are exact: grids, close points, integers. Shewchuk has
//! an extra stage between B and C, a speed-up for rare cases that is not needed here.

use core::cmp::Ordering;

use super::Predicate;
use crate::expansion::{Difference, Expansion};

/// Half the distance between 1 and the next `f64`: largest relative rounding error.
const EPSILON: f64 = f64::EPSILON / 2.0;

/// Smallest and largest magnitude of a nonzero coordinate.
///
/// For a determinant of degree d and coordinates of magnitude 2^min to 2^max:
/// - coordinates, and then their differences, are multiples of 2^(min − 52). Every
///   intermediate value is a multiple of 2^(d (min − 52)), which must be at least 2⁻¹⁰⁷⁴,
///   the smallest `f64`. Nothing is then lost to underflow;
/// - differences are at most 2^(max + 1). The largest sums are at most 2^(2 max + 3),
///   2^(3 max + 6) and 2^(4 max + 8) for d = 2, 3, 4, and must be at most 2¹⁰²³.
#[inline]
pub(super) fn domain(predicate: Predicate) -> (f64, f64) {
    // 2^e has the bits (1023 + e) << 52.
    const ORIENT2D: (f64, f64) = (
        f64::from_bits((1023 - 485) << 52),
        f64::from_bits((1023 + 510) << 52),
    );
    const ORIENT3D: (f64, f64) = (
        f64::from_bits((1023 - 306) << 52),
        f64::from_bits((1023 + 339) << 52),
    );
    const INCIRCLE: (f64, f64) = (
        f64::from_bits((1023 - 216) << 52),
        f64::from_bits((1023 + 253) << 52),
    );
    match predicate {
        Predicate::Orient2d => ORIENT2D,
        Predicate::Orient3d => ORIENT3D,
        Predicate::Incircle => INCIRCLE,
    }
}

/// Sign of `value` if it is larger than its error, zero included when the bound is zero:
/// every term of the determinant is then exactly zero.
#[inline]
fn certain_sign(value: f64, error: f64) -> Option<Ordering> {
    if value > error {
        Some(Ordering::Greater)
    } else if -value > error {
        Some(Ordering::Less)
    } else if error == 0.0 {
        Some(Ordering::Equal)
    } else {
        None
    }
}

/// Positive if `a`, `b`, `c` turn counterclockwise.
#[inline]
pub(super) fn orient2d(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> Ordering {
    const ERROR: f64 = (3.0 + 16.0 * EPSILON) * EPSILON;
    let left = (a[0] - c[0]) * (b[1] - c[1]);
    let right = (a[1] - c[1]) * (b[0] - c[0]);
    let magnitude = left.abs() + right.abs();
    certain_sign(left - right, ERROR * magnitude)
        .unwrap_or_else(|| orient2d_exact(a, b, c, magnitude))
}

#[cold]
#[inline(never)]
fn orient2d_exact(a: [f64; 2], b: [f64; 2], c: [f64; 2], magnitude: f64) -> Ordering {
    const ERROR: f64 = (2.0 + 12.0 * EPSILON) * EPSILON;
    let [acx, acy] = differences(a, c);
    let [bcx, bcy] = differences(b, c);
    let rounded = minor(
        [acx.rounded(), acy.rounded()],
        [bcx.rounded(), bcy.rounded()],
    );
    if !any_rounded(&[acx, acy, bcx, bcy]) {
        return rounded.sign();
    }
    certain_sign(rounded.estimate(), ERROR * magnitude)
        .unwrap_or_else(|| minor([acx, acy], [bcx, bcy]).sign())
}

/// Point where the line through `a` and `b` crosses the one through `c` and `d`.
pub(crate) fn line_crossing([a, b, c, d]: [[f64; 2]; 4]) -> [f64; 2] {
    // Distances to the second line, with the same unit, and their difference. Each is rounded
    // once from the exact value, so that nearly parallel lines lose no digits.
    let distance = |p: [f64; 2]| minor(differences(c, p), differences(d, p)).estimate();
    let (from_a, from_b) = (distance(a), distance(b));
    let total = minor(differences(b, a), differences(d, c)).estimate();
    // From the closest end.
    let (start, end, t) = if from_a.abs() <= from_b.abs() {
        (a, b, from_a / total)
    } else {
        (b, a, -from_b / total)
    };
    core::array::from_fn(|i| start[i] + (end[i] - start[i]) * t)
}

/// Center of the circle through three points.
pub(crate) fn circle_center([a, b, c]: [[f64; 2]; 3]) -> [f64; 2] {
    let (u, v) = (differences(b, a), differences(c, a));
    // Each is rounded once from the exact value, so that points nearly on a line lose no digits.
    let twice_area = minor(u, v).estimate();
    let (u_square, v_square) = (square(u), square(v));
    let offset = |i: usize| -> f64 {
        let left: Expansion<64> = u_square.mul(&v[i]);
        left.sub::<64, 128>(&v_square.mul(&u[i])).estimate()
    };
    let scale = 2.0 * twice_area;
    [a[0] + offset(1) / scale, a[1] - offset(0) / scale]
}

/// Order of the distances from `p` to `a` and to `b`.
pub(crate) fn compare_distances(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> Ordering {
    // Both squares have at most 2 roundings, and their sum one; then one for the difference.
    const ERROR: f64 = (5.0 + 32.0 * EPSILON) * EPSILON;
    let [to_a, to_b] = [a, b].map(|q| {
        let (x, y) = (q[0] - p[0], q[1] - p[1]);
        x * x + y * y
    });
    certain_sign(to_a - to_b, ERROR * (to_a + to_b)).unwrap_or_else(|| {
        let [to_a, to_b] = [a, b].map(|q| square(differences(q, p)));
        to_a.sub::<16, 32>(&to_b).sign()
    })
}

/// Positive if `d` sees `a`, `b`, `c` in clockwise order.
#[inline]
pub(super) fn orient3d(a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]) -> Ordering {
    const ERROR: f64 = (7.0 + 56.0 * EPSILON) * EPSILON;
    let [ad, bd, cd] = [a, b, c].map(|p| [p[0] - d[0], p[1] - d[1], p[2] - d[2]]);
    let (bc, bc_magnitude) = rounded_minor(bd, cd);
    let (ca, ca_magnitude) = rounded_minor(cd, ad);
    let (ab, ab_magnitude) = rounded_minor(ad, bd);
    let determinant = ad[2] * bc + bd[2] * ca + cd[2] * ab;
    let magnitude =
        bc_magnitude * ad[2].abs() + ca_magnitude * bd[2].abs() + ab_magnitude * cd[2].abs();
    certain_sign(determinant, ERROR * magnitude)
        .unwrap_or_else(|| orient3d_exact(a, b, c, d, magnitude))
}

#[cold]
#[inline(never)]
fn orient3d_exact(a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3], magnitude: f64) -> Ordering {
    /// Exact determinant of three rows.
    fn determinant([a, b, c]: [[Difference; 3]; 3]) -> Expansion<192> {
        let term = |p: [Difference; 3], q: [Difference; 3], r: [Difference; 3]| -> Expansion<64> {
            minor([q[0], q[1]], [r[0], r[1]]).mul(&p[2])
        };
        let sum: Expansion<128> = term(a, b, c).add(&term(b, c, a));
        sum.add(&term(c, a, b))
    }
    const ERROR: f64 = (3.0 + 28.0 * EPSILON) * EPSILON;
    let rows = [a, b, c].map(|p| differences(p, d));
    let rounded = determinant(rows.map(|row| row.map(Difference::rounded)));
    if !any_rounded(rows.as_flattened()) {
        return rounded.sign();
    }
    certain_sign(rounded.estimate(), ERROR * magnitude).unwrap_or_else(|| determinant(rows).sign())
}

/// Positive if `d` is inside the circle through `a`, `b`, `c`, in counterclockwise order.
#[inline]
pub(super) fn incircle(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> Ordering {
    const ERROR: f64 = (10.0 + 96.0 * EPSILON) * EPSILON;
    let [ad, bd, cd] = [a, b, c].map(|p| [p[0] - d[0], p[1] - d[1]]);
    let [a_lift, b_lift, c_lift] = [ad, bd, cd].map(|p| p[0] * p[0] + p[1] * p[1]);
    let (bc, bc_magnitude) = rounded_minor(bd, cd);
    let (ca, ca_magnitude) = rounded_minor(cd, ad);
    let (ab, ab_magnitude) = rounded_minor(ad, bd);
    let determinant = a_lift * bc + b_lift * ca + c_lift * ab;
    let magnitude = bc_magnitude * a_lift + ca_magnitude * b_lift + ab_magnitude * c_lift;
    certain_sign(determinant, ERROR * magnitude)
        .unwrap_or_else(|| incircle_exact(a, b, c, d, magnitude))
}

#[cold]
#[inline(never)]
fn incircle_exact(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2], magnitude: f64) -> Ordering {
    /// Exact determinant of three rows (x, y, x² + y²).
    fn determinant([a, b, c]: [[Difference; 2]; 3]) -> Expansion<1536> {
        let term = |p: [Difference; 2], q, r| -> Expansion<512> {
            let minor = minor(q, r);
            let [x, y] = p.map(|w| minor.mul::<64>(&w).mul::<256>(&w));
            x.add(&y)
        };
        let sum: Expansion<1024> = term(a, b, c).add(&term(b, c, a));
        sum.add(&term(c, a, b))
    }
    const ERROR: f64 = (4.0 + 48.0 * EPSILON) * EPSILON;
    let rows = [a, b, c].map(|p| differences(p, d));
    let rounded = determinant(rows.map(|row| row.map(Difference::rounded)));
    if !any_rounded(rows.as_flattened()) {
        return rounded.sign();
    }
    certain_sign(rounded.estimate(), ERROR * magnitude).unwrap_or_else(|| determinant(rows).sign())
}

fn differences<const N: usize>(p: [f64; N], q: [f64; N]) -> [Difference; N] {
    core::array::from_fn(|i| Difference::new(p[i], q[i]))
}

fn any_rounded(differences: &[Difference]) -> bool {
    differences.iter().any(Difference::is_rounded)
}

/// px qy − py qx, exactly.
fn minor(p: [Difference; 2], q: [Difference; 2]) -> Expansion<16> {
    let left: Expansion<8> = p[0].expansion().mul(&q[1]);
    left.sub::<8, 16>(&p[1].expansion().mul(&q[0]))
}

/// px² + py², exactly.
fn square(p: [Difference; 2]) -> Expansion<16> {
    let [x, y] = p.map(|w| -> Expansion<8> { w.expansion().mul(&w) });
    x.add(&y)
}

/// px qy − py qx in floating point, and the sum of the magnitudes of both products.
#[inline]
fn rounded_minor<const N: usize>(p: [f64; N], q: [f64; N]) -> (f64, f64) {
    let (left, right) = (p[0] * q[1], p[1] * q[0]);
    (left - right, left.abs() + right.abs())
}
