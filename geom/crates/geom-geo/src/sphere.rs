// SPDX-License-Identifier: MIT OR Apache-2.0
//! Two older formulas for distances: fast and approximate, or iterative.

use geom_core::Point2;
use geom_core::num::Float;

use crate::math::{Turn, difference, is_zero, square};
use crate::{Ellipsoid, Error};

/// Distance on a sphere, between two points in degrees, longitude first.
///
/// With the [mean radius](Ellipsoid::mean_radius) of the Earth, the error is at most 0.6%, since
/// the Earth is not a sphere. Use [`Geodesic`](crate::Geodesic) for precise results.
///
/// ```
/// use geom_core::Point;
/// use geom_geo::{Ellipsoid, haversine};
///
/// let dakar = Point::new([-17.4467, 14.6928]);
/// let nairobi = Point::new([36.8219, -1.2921]);
/// let distance = haversine(dakar, nairobi, Ellipsoid::WGS84.mean_radius());
/// assert_eq!((distance / 1000.0).round(), 6228.0);
/// ```
#[must_use]
pub fn haversine<T: Float>(from: Point2<T>, to: Point2<T>, radius: T) -> T {
    let two = T::one() + T::one();
    let degree = T::PI / T::from_f64(180.0);
    let half_sine = |x: T| {
        let sin = (x * degree / two).sin();
        sin * sin
    };
    let h = half_sine(to.y() - from.y())
        + (from.y() * degree).cos() * (to.y() * degree).cos() * half_sine(to.x() - from.x());
    // Rounding may go beyond 1 for opposite points.
    two * radius * h.sqrt().min(T::one()).asin()
}

/// Distance on an ellipsoid, between two points in degrees, longitude first, by the iterations
/// of T. Vincenty (1975). To compare with other software: [`Geodesic`](crate::Geodesic) is more
/// precise, and always has a result.
///
/// The error is less than 0.5 mm.
///
/// # Errors
///
/// - [`Error::InvalidCoordinate`] if a latitude is not between −90° and 90°, or a longitude is
///   infinite or NaN.
/// - [`Error::NoConvergence`] for some points nearly opposite to each other.
pub fn vincenty(from: Point2<f64>, to: Point2<f64>, ellipsoid: &Ellipsoid) -> Result<f64, Error> {
    let is_valid = |p: Point2<f64>| p.x().is_finite() && p.y().abs() <= 90.0;
    if !is_valid(from) || !is_valid(to) {
        return Err(Error::InvalidCoordinate);
    }
    let (b, f) = (ellipsoid.semi_minor(), ellipsoid.flattening());
    let reduced = |latitude: f64| {
        let phi = Turn::from_degrees(latitude);
        let sin = phi.sin * (1.0 - f);
        Turn { sin, ..phi }.unit()
    };
    let (u1, u2) = (reduced(from.y()), reduced(to.y()));
    let (longitude, rest) = difference(from.x(), to.x());
    let target = (longitude + rest) * crate::math::DEGREE;
    let mut lambda = target;
    for _ in 0..200 {
        let turn = Turn::from_radians(lambda);
        let sigma = Turn {
            sin: Float::hypot(
                u2.cos * turn.sin,
                u1.cos * u2.sin - u1.sin * u2.cos * turn.cos,
            ),
            cos: u1.sin * u2.sin + u1.cos * u2.cos * turn.cos,
        };
        if is_zero(sigma.sin) {
            // Same point; or opposite ones, where the method does not work.
            return if sigma.cos > 0.0 {
                Ok(0.0)
            } else {
                Err(Error::NoConvergence)
            };
        }
        let arc = sigma.to_radians();
        let sin_alpha = u1.cos * u2.cos * turn.sin / sigma.sin;
        let cos2_alpha = 1.0 - square(sin_alpha);
        // Twice the arc from the equator to the middle. Along the equator, it does not matter.
        let middle = if cos2_alpha > 0.0 {
            sigma.cos - 2.0 * u1.sin * u2.sin / cos2_alpha
        } else {
            0.0
        };
        let c = f / 16.0 * cos2_alpha * (4.0 + f * (4.0 - 3.0 * cos2_alpha));
        let bend = middle + c * sigma.cos * (2.0 * square(middle) - 1.0);
        let next = target + (1.0 - c) * f * sin_alpha * (arc + c * sigma.sin * bend);
        if next.abs() > core::f64::consts::PI {
            return Err(Error::NoConvergence);
        }
        let is_done = (next - lambda).abs() < 1e-12;
        lambda = next;
        if is_done {
            let u_squared = cos2_alpha * (square(ellipsoid.semi_major() / b) - 1.0);
            let a = 1.0
                + u_squared / 16384.0
                    * (4096.0 + u_squared * (-768.0 + u_squared * (320.0 - 175.0 * u_squared)));
            let b_factor = u_squared / 1024.0
                * (256.0 + u_squared * (-128.0 + u_squared * (74.0 - 47.0 * u_squared)));
            let bend = sigma.cos * (2.0 * square(middle) - 1.0)
                - b_factor / 6.0
                    * middle
                    * (4.0 * square(sigma.sin) - 3.0)
                    * (4.0 * square(middle) - 3.0);
            let shift = b_factor * sigma.sin * (middle + b_factor / 4.0 * bend);
            return Ok(b * a * (arc - shift));
        }
    }
    Err(Error::NoConvergence)
}
