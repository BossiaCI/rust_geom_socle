// SPDX-License-Identifier: MIT OR Apache-2.0
//! Trigonometry in degrees, as precise as in radians. Adapted from `GeographicLib`: see the
//! notice in [`crate::geodesic`].

use geom_core::num::Float;

pub(crate) const DEGREE: f64 = core::f64::consts::PI / 180.0;

/// Square root of the smallest normal number.
pub(crate) const TINY: f64 = 1.491_668_146_240_041_3e-154;

/// Sine and cosine of an angle, or any vector in this direction.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Turn {
    pub(crate) sin: f64,
    pub(crate) cos: f64,
}

impl Turn {
    pub(crate) fn from_radians(x: f64) -> Self {
        let (sin, cos) = Float::sin_cos(x);
        Self { sin, cos }
    }

    /// Exact for multiples of 90°: the angle is first brought within 45° of one, without error.
    pub(crate) fn from_degrees(x: f64) -> Self {
        Self::reduced(x, |r| r)
    }

    /// Same for the sum of two numbers, where the second one is tiny. Rounded by [`blunt`].
    pub(crate) fn from_degrees_sum(x: f64, rest: f64) -> Self {
        Self::reduced(x, |r| blunt(r + rest))
    }

    fn reduced(x: f64, adjust: impl Fn(f64) -> f64) -> Self {
        let x = x % 360.0;
        let quarters = Float::round(x / 90.0);
        let r = adjust(x - quarters * 90.0);
        let Self { sin, cos } = Self::from_radians(r * DEGREE);
        #[allow(clippy::cast_possible_truncation)] // Between −4 and 4.
        let [sin, cos] = match (quarters as i32).rem_euclid(4) {
            0 => [sin, cos],
            1 => [cos, -sin],
            2 => [-sin, -cos],
            _ => [-cos, sin],
        };
        let sin = if is_zero(sin) { sin.copysign(x) } else { sin };
        // Never −0.
        Self {
            sin,
            cos: cos + 0.0,
        }
    }

    /// Angle between −180° and 180°.
    pub(crate) fn to_degrees(self) -> f64 {
        let Self { sin: y, cos: x } = self;
        // The arctangent is for an angle between −45° and 45°.
        if y.abs() > x.abs() {
            let angle = Float::atan2(x, y.abs()) / DEGREE;
            return (90.0 - angle).copysign(y);
        }
        let angle = Float::atan2(y, x.abs()) / DEGREE;
        if x.is_sign_negative() {
            180.0_f64.copysign(y) - angle
        } else {
            angle
        }
    }

    pub(crate) fn to_radians(self) -> f64 {
        Float::atan2(self.sin, self.cos)
    }

    /// Same direction, with a length of 1.
    pub(crate) fn unit(self) -> Self {
        let length = Float::hypot(self.sin, self.cos);
        Self {
            sin: self.sin / length,
            cos: self.cos / length,
        }
    }

    pub(crate) fn plus(self, other: Self) -> Self {
        Self {
            sin: self.sin * other.cos + self.cos * other.sin,
            cos: self.cos * other.cos - self.sin * other.sin,
        }
    }

    pub(crate) fn minus(self, other: Self) -> Self {
        Self {
            sin: self.sin * other.cos - self.cos * other.sin,
            cos: self.cos * other.cos + self.sin * other.sin,
        }
    }
}

/// Exactly zero: for degenerate cases.
#[allow(clippy::float_cmp)]
pub(crate) fn is_zero(x: f64) -> bool {
    x == 0.0
}

pub(crate) fn square(x: f64) -> f64 {
    x * x
}

/// Rounds angles close to 0 to a multiple of 2⁻⁵⁷ degree, less than 1 nm: this avoids
/// underflow with tiny angles.
pub(crate) fn blunt(x: f64) -> f64 {
    let limit = 1.0 / 16.0;
    let gap = limit - x.abs();
    let rounded = if gap > 0.0 { limit - gap } else { x.abs() };
    rounded.copysign(x)
}

/// Remainder of the division by `period`, between minus half of it and half of it. Exact.
pub(crate) fn centered(x: f64, period: f64) -> f64 {
    let r = x % period;
    if r.abs() > period / 2.0 {
        r - period.copysign(r)
    } else {
        r
    }
}

/// Same longitude between −180° and 180°.
pub(crate) fn normalize_degrees(x: f64) -> f64 {
    centered(x, 360.0)
}

/// Sum, and its rounding error (Knuth).
pub(crate) fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let sum = a + b;
    let a_part = sum - b;
    let b_part = sum - a_part;
    (sum, (a - a_part) + (b - b_part))
}

/// `to − from` between −180° and 180°, and its rounding error.
pub(crate) fn difference(from: f64, to: f64) -> (f64, f64) {
    let (d, rest) = two_sum(normalize_degrees(-from), normalize_degrees(to));
    let (d, rest) = two_sum(normalize_degrees(d), rest);
    // Sign of 0 and 180°.
    if is_zero(d) || d.abs() >= 180.0 {
        let sign = if is_zero(rest) { to - from } else { -rest };
        (d.copysign(sign), rest)
    } else {
        (d, rest)
    }
}

/// Polynomial with the coefficient of the highest degree first (Horner).
pub(crate) fn polynomial(coefficients: &[f64], x: f64) -> f64 {
    coefficients.iter().fold(0.0, |y, c| y * x + c)
}

/// Sum with more than 100 bits.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Accumulator {
    sum: f64,
    rest: f64,
}

impl Accumulator {
    pub(crate) fn add(&mut self, x: f64) {
        let (z, rest) = two_sum(x, self.rest);
        (self.sum, self.rest) = two_sum(z, self.sum);
        if is_zero(self.sum) {
            self.sum = rest;
        } else {
            self.rest += rest;
        }
    }

    /// Brings the sum between minus half of `period` and half of it.
    pub(crate) fn center(&mut self, period: f64) {
        self.sum = centered(self.sum, period);
        self.add(0.0);
    }

    pub(crate) fn sum(self) -> f64 {
        self.sum
    }
}
