// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shortest paths on an ellipsoid.
//!
//! Method of C. F. F. Karney, *Algorithms for geodesics*, J. Geodesy 87, 43–55 (2013),
//! <https://doi.org/10.1007/s00190-012-0578-z>. Adapted from his C library `GeographicLib`
//! 2.2, without the parts for ellipsoids that are elongated or flatter than 1/100.
//!
//! The path from a point to another one is computed on a sphere, where each point gets its
//! *reduced* latitude β, with tan β = (1 − f) tan φ. Azimuths α stay the same. Arcs σ and
//! longitudes ω on this sphere give distances and longitudes on the ellipsoid with integrals,
//! computed as series in ε, a small number for each path.
//!
//! `GeographicLib` has this license:
//!
//! > The MIT License (MIT).
//! >
//! > Copyright (c) 2012-2025, Charles Karney
//! >
//! > Permission is hereby granted, free of charge, to any person
//! > obtaining a copy of this software and associated documentation
//! > files (the "Software"), to deal in the Software without
//! > restriction, including without limitation the rights to use, copy,
//! > modify, merge, publish, distribute, sublicense, and/or sell copies
//! > of the Software, and to permit persons to whom the Software is
//! > furnished to do so, subject to the following conditions:
//! >
//! > The above copyright notice and this permission notice shall be
//! > included in all copies or substantial portions of the Software.
//! >
//! > THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
//! > EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
//! > MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
//! > NONINFRINGEMENT.  IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT
//! > HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
//! > WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! > OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
//! > DEALINGS IN THE SOFTWARE.

mod series;

use geom_core::num::Float;
use geom_core::{LineString, LinearRing, Point, Point2, Polygon};

use crate::math::{
    Accumulator, DEGREE, TINY, Turn, blunt, centered, difference, is_zero, normalize_degrees,
    polynomial, square,
};
use crate::{Ellipsoid, Error};
use series::{A1, A2, A3, C1, C1P, C2, C3, C4, value};

/// Precise distances, azimuths and areas on an [`Ellipsoid`].
///
/// Points are longitudes and latitudes **in degrees, in this order**, as in GeoJSON. Azimuths
/// are in degrees from the north, positive to the east, between −180° and 180°. Distances are
/// in the unit of the ellipsoid: meters.
///
/// The error is less than 15 nm on the Earth, and every pair of points has a solution.
///
/// ```
/// use geom_core::Point;
/// use geom_geo::{Ellipsoid, Geodesic};
///
/// let earth = Geodesic::new(&Ellipsoid::WGS84);
/// let dakar = Point::new([-17.4467, 14.6928]);
/// let nairobi = Point::new([36.8219, -1.2921]);
/// let path = earth.inverse(dakar, nairobi)?;
/// assert_eq!((path.distance / 1000.0).round(), 6232.0);
/// // The same distance, in the same direction, leads there.
/// let (end, _) = earth.direct(dakar, path.start_azimuth, path.distance)?;
/// assert!((end.x() - 36.8219).abs() < 1e-12 && (end.y() + 1.2921).abs() < 1e-12);
/// # Ok::<(), geom_geo::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct Geodesic {
    a: f64,
    f: f64,
    /// 1 − f, the ratio of the tangents of both latitudes.
    f1: f64,
    e2: f64,
    /// e² / (1 − e²).
    ep2: f64,
    /// Third flattening, (a − b) / (a + b).
    n: f64,
    b: f64,
    /// Square of the radius of the sphere with the same area.
    authalic2: f64,
    /// Arc below which the sphere is precise enough to find the azimuth.
    short: f64,
    /// Coefficients of the series in ε, which depend on n only.
    a3: [f64; 6],
    c3: [f64; 15],
    c4: [f64; 21],
}

/// Shortest path between two points: see [`Geodesic::inverse`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeodesicPath {
    /// Length, in meters.
    pub distance: f64,
    /// Direction at the first point, in degrees from the north, positive to the east.
    pub start_azimuth: f64,
    /// Direction at the second point, going further: not back to the first one.
    pub end_azimuth: f64,
}

/// Path that goes straight on from a point: see [`Geodesic::line`].
#[derive(Debug, Clone)]
pub struct GeodesicLine {
    b: f64,
    f1: f64,
    longitude: f64,
    /// Azimuth where the line crosses the equator.
    alpha0: Turn,
    /// Arc from the equator to the start.
    sigma1: Turn,
    /// Longitude on the sphere, from the equator to the start.
    omega1: Turn,
    tau1: Turn,
    a1: f64,
    b11: f64,
    c1p: [f64; 7],
    a3c: f64,
    b31: f64,
    c3: [f64; 6],
}

/// Point on the sphere.
#[derive(Clone, Copy)]
struct Reduced {
    beta: Turn,
    /// √(1 + e'² sin² β).
    dn: f64,
}

/// Path on the sphere that a start azimuth gives.
struct Trial {
    /// Difference between the longitude reached and the one wanted.
    error: f64,
    /// Its derivative with respect to the azimuth.
    slope: f64,
    alpha2: Turn,
    sigma12: f64,
    sigma: [Turn; 2],
    epsilon: f64,
    /// Longitude on the sphere minus the one on the ellipsoid.
    shift: f64,
}

struct Solution {
    distance: f64,
    alpha: [Turn; 2],
    /// Area between the path and the equator.
    area: f64,
}

impl Geodesic {
    /// Prepares the series for this ellipsoid.
    #[must_use]
    pub fn new(ellipsoid: &Ellipsoid) -> Self {
        let (a, f) = (ellipsoid.semi_major(), ellipsoid.flattening());
        let f1 = 1.0 - f;
        let e2 = ellipsoid.eccentricity_squared();
        let n = f / (2.0 - f);
        let b = a * f1;
        let e = Float::sqrt(e2);
        let stretch = if is_zero(e) { 1.0 } else { Float::atanh(e) / e };
        Self {
            a,
            f,
            f1,
            e2,
            ep2: e2 / square(f1),
            n,
            b,
            authalic2: f64::midpoint(square(a), square(b) * stretch),
            short: 0.1 * Float::sqrt(f64::EPSILON)
                / Float::sqrt(f.max(0.001) * (1.0 - f / 2.0) / 2.0),
            a3: A3.map(|row| value(row, n)),
            c3: C3.map(|row| value(row, n)),
            c4: C4.map(|row| value(row, n)),
        }
    }

    /// Shortest path between two points.
    ///
    /// If several paths are as short, between two poles for example, one of them.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidCoordinate`] if a latitude is not between −90° and 90°, or a longitude
    /// is infinite or NaN.
    pub fn inverse(&self, from: Point2<f64>, to: Point2<f64>) -> Result<GeodesicPath, Error> {
        let solution = self.solve(checked(from)?, checked(to)?, false);
        let [start_azimuth, end_azimuth] = solution.alpha.map(Turn::to_degrees);
        Ok(GeodesicPath {
            distance: solution.distance,
            start_azimuth,
            end_azimuth,
        })
    }

    /// Distance between two points, along the shortest path.
    ///
    /// # Errors
    ///
    /// See [`inverse`](Self::inverse).
    pub fn distance(&self, from: Point2<f64>, to: Point2<f64>) -> Result<f64, Error> {
        Ok(self.solve(checked(from)?, checked(to)?, false).distance)
    }

    /// Where one arrives from a point, in a direction, after a distance; and the azimuth there.
    /// With a negative distance, backwards. The longitude is between −180° and 180°.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidCoordinate`] if a latitude is not between −90° and 90°, or another number
    /// is infinite or NaN.
    pub fn direct(
        &self,
        from: Point2<f64>,
        azimuth: f64,
        distance: f64,
    ) -> Result<(Point2<f64>, f64), Error> {
        if !distance.is_finite() {
            return Err(Error::InvalidCoordinate);
        }
        Ok(self.line(from, azimuth)?.position(distance))
    }

    /// Line from a point, in a direction: to find many points on it.
    ///
    /// # Errors
    ///
    /// See [`direct`](Self::direct).
    pub fn line(&self, from: Point2<f64>, azimuth: f64) -> Result<GeodesicLine, Error> {
        let [longitude, latitude] = checked(from)?;
        if !azimuth.is_finite() {
            return Err(Error::InvalidCoordinate);
        }
        let alpha1 = Turn::from_degrees(blunt(normalize_degrees(azimuth)));
        let beta1 = self.reduced(blunt(latitude)).beta;
        let alpha0 = equator_azimuth(alpha1, beta1);
        // On the equator, towards the east or the west, σ starts at 0.
        let is_equator = is_zero(beta1.sin) && is_zero(alpha1.cos);
        let cos = if is_equator {
            1.0
        } else {
            beta1.cos * alpha1.cos
        };
        let omega1 = Turn {
            sin: alpha0.sin * beta1.sin,
            cos,
        };
        let sigma1 = Turn {
            sin: beta1.sin,
            cos,
        }
        .unit();
        let epsilon = self.epsilon(alpha0);
        let c1 = powers(&C1, epsilon);
        let b11 = sine_series(sigma1, &c1);
        let c3 = self.c3(epsilon);
        Ok(GeodesicLine {
            b: self.b,
            f1: self.f1,
            longitude,
            alpha0,
            sigma1,
            omega1,
            tau1: sigma1.plus(Turn::from_radians(b11)),
            a1: a1(epsilon),
            b11,
            c1p: powers(&C1P, epsilon),
            a3c: -self.f * alpha0.sin * polynomial(&self.a3, epsilon),
            b31: sine_series(sigma1, &c3),
            c3,
        })
    }

    /// Length of a line whose sides are shortest paths.
    ///
    /// # Errors
    ///
    /// See [`inverse`](Self::inverse).
    pub fn length(&self, line: &LineString<f64>) -> Result<f64, Error> {
        let mut length = Accumulator::default();
        for side in line.points().windows(2) {
            length.add(self.distance(side[0], side[1])?);
        }
        Ok(length.sum())
    }

    /// Area of a polygon whose sides are shortest paths, in square meters.
    ///
    /// The polygon may contain a pole, or cross the meridian 180°. Each ring surrounds the
    /// smaller of the two parts that it makes of the Earth.
    ///
    /// ```
    /// use geom_core::{Aabb, Point, Polygon};
    /// use geom_geo::{Ellipsoid, Geodesic};
    ///
    /// // One degree by one degree, on the equator. The sides follow the parallels only there.
    /// let square = Aabb::from_corners(Point::new([0.0, 0.0]), Point::new([1.0, 1.0]));
    /// let area = Geodesic::new(&Ellipsoid::WGS84).area(&Polygon::from(square))?;
    /// assert_eq!((area / 1e6).round(), 12_309.0);
    /// # Ok::<(), geom_geo::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// See [`inverse`](Self::inverse).
    pub fn area(&self, polygon: &Polygon<f64>) -> Result<f64, Error> {
        let mut area = Accumulator::default();
        for (i, ring) in polygon.rings().iter().enumerate() {
            let ring_area = self.ring_area(ring)?.abs();
            area.add(if i == 0 { ring_area } else { -ring_area });
        }
        Ok(area.sum())
    }

    /// Positive if the smaller side of the ring is on its left.
    fn ring_area(&self, ring: &LinearRing<f64>) -> Result<f64, Error> {
        let mut area = Accumulator::default();
        let mut is_odd = false;
        for side in ring.points().windows(2) {
            let [from, to] = [checked(side[0])?, checked(side[1])?];
            area.add(-self.solve(from, to, true).area);
            is_odd ^= crosses_origin(from[0], to[0]);
        }
        let earth = 4.0 * core::f64::consts::PI * self.authalic2;
        area.center(earth);
        if is_odd {
            // Around a pole, the equator is on the other side.
            area.add(-(earth / 2.0).copysign(area.sum()));
        }
        Ok(area.sum())
    }

    /// ε for a line: between 0 and n.
    fn epsilon(&self, alpha0: Turn) -> f64 {
        let k2 = square(alpha0.cos) * self.ep2;
        k2 / (2.0 * (1.0 + Float::sqrt(1.0 + k2)) + k2)
    }

    fn c3(&self, epsilon: f64) -> [f64; 6] {
        // Index 0 is not used.
        let mut c = [0.0; 6];
        let (mut power, mut start) = (1.0, 0);
        for (c, count) in c[1..].iter_mut().zip((1..6).rev()) {
            power *= epsilon;
            *c = power * polynomial(&self.c3[start..start + count], epsilon);
            start += count;
        }
        c
    }

    fn c4(&self, epsilon: f64) -> [f64; 6] {
        let mut c = [0.0; 6];
        let (mut power, mut start) = (1.0, 0);
        for (c, count) in c.iter_mut().zip((1..7).rev()) {
            *c = power * polynomial(&self.c4[start..start + count], epsilon);
            power *= epsilon;
            start += count;
        }
        c
    }

    fn reduced(&self, latitude: f64) -> Reduced {
        let phi = Turn::from_degrees(latitude);
        let beta = Turn {
            sin: phi.sin * self.f1,
            cos: phi.cos,
        };
        let beta = beta.unit();
        let cos = beta.cos.max(TINY); // Poles too have a longitude.
        self.with_dn(Turn { cos, ..beta })
    }

    fn with_dn(&self, beta: Turn) -> Reduced {
        let dn = Float::sqrt(1.0 + self.ep2 * square(beta.sin));
        Reduced { beta, dn }
    }

    /// Solves the inverse problem, for points `[longitude, latitude]`.
    fn solve(&self, from: [f64; 2], to: [f64; 2], with_area: bool) -> Solution {
        // With symmetries, the first point is the farthest from the equator, in the southern
        // hemisphere, and the second one to the east.
        let (longitude, rest) = difference(from[0], to[0]);
        let mut east = 1.0_f64.copysign(longitude);
        let (longitude, rest) = (longitude * east, rest * east);
        let lambda = Turn::from_degrees_sum(longitude, rest);
        let supplement = (180.0 - longitude) - rest;
        let [mut first, mut second] = [from[1], to[1]].map(blunt);
        let is_swapped = first.abs() < second.abs();
        if is_swapped {
            east = -east;
            (first, second) = (second, first);
        }
        let north = if first.is_sign_negative() { 1.0 } else { -1.0 };
        let [start, mut end] = [first * north, second * north].map(|x| self.reduced(x).beta);
        // Rounding must not hide that the latitudes are the same.
        #[allow(clippy::float_cmp)]
        if start.cos < -start.sin {
            if end.cos == start.cos {
                end.sin = start.sin.copysign(end.sin);
            }
        } else if end.sin.abs() == -start.sin {
            end.cos = start.cos;
        }
        let [start, end] = [start, end].map(|beta| self.with_dn(beta));

        let is_meridian = first.abs() >= 90.0 || is_zero(lambda.sin);
        let is_equator = is_zero(start.beta.sin) && supplement >= self.f * 180.0;
        let (distance, alpha, omega12) = if is_meridian {
            self.along_meridian(start, end, lambda)
        } else if is_equator {
            let east = Turn { sin: 1.0, cos: 0.0 };
            let lambda12 = longitude * DEGREE;
            let omega12 = Turn::from_radians(lambda12 / self.f1);
            (self.a * lambda12, [east; 2], omega12)
        } else {
            self.between(start, end, lambda, longitude * DEGREE)
        };
        let area = if with_area {
            let path = [(start.beta, alpha[0]), (end.beta, alpha[1])];
            let omega12 = (!is_meridian).then_some(omega12);
            let sign = if is_swapped { -1.0 } else { 1.0 };
            self.area_below(path, omega12) * sign * east * north
        } else {
            0.0
        };
        let swap_sign = if is_swapped { -1.0 } else { 1.0 };
        let mut alpha = alpha.map(|alpha| Turn {
            sin: alpha.sin * swap_sign * east,
            cos: alpha.cos * swap_sign * north,
        });
        if is_swapped {
            alpha.reverse();
        }
        Solution {
            distance,
            alpha,
            area,
        }
    }

    /// Path through a pole, or on one side of it.
    fn along_meridian(&self, start: Reduced, end: Reduced, lambda: Turn) -> (f64, [Turn; 2], Turn) {
        let north = Turn { sin: 0.0, cos: 1.0 };
        let sigma = [
            Turn {
                sin: start.beta.sin,
                cos: lambda.cos * start.beta.cos,
            },
            end.beta,
        ];
        let arc = arc_between(sigma);
        // Points less than 1 nm apart, whose distance may be negative, because of rounding.
        let distance = (self.b * distance_ratio(self.n, arc, sigma)).max(0.0);
        (distance, [lambda, north], lambda)
    }

    /// General case. Returns the distance, both azimuths, and the longitude on the sphere.
    fn between(
        &self,
        start: Reduced,
        end: Reduced,
        lambda: Turn,
        lambda12: f64,
    ) -> (f64, [Turn; 2], Turn) {
        let mut alpha1 = match self.first_guess(start.beta, end.beta, lambda, lambda12) {
            Guess::Done {
                arc,
                alpha,
                stretch,
            } => {
                let omega12 = Turn::from_radians(lambda12 / (self.f1 * stretch));
                return (arc * self.b * stretch, alpha, omega12);
            }
            Guess::Start(alpha1) => alpha1,
        };
        // Newton's method. The longitude reached grows with the azimuth: the solution stays
        // between two bounds, whose middle is the next try if the method would leave them.
        let mut bounds = [1.0, -1.0].map(|cos| Turn { sin: TINY, cos });
        let (mut is_last, mut is_close) = (false, false);
        let mut count = 0;
        let trial = loop {
            let trial = self.try_azimuth(start, end, alpha1, lambda);
            let limit = if is_close { 8.0 } else { 1.0 } * f64::EPSILON;
            // Written so that NaN ends the loop.
            let is_far = trial.error.abs() >= limit;
            if is_last || !is_far || count == 80 {
                break trial;
            }
            let slope_of = |turn: Turn| turn.cos / turn.sin;
            let is_slow = count > 20;
            if trial.error > 0.0 && (is_slow || slope_of(alpha1) > slope_of(bounds[1])) {
                bounds[1] = alpha1;
            } else if trial.error < 0.0 && (is_slow || slope_of(alpha1) < slope_of(bounds[0])) {
                bounds[0] = alpha1;
            }
            count += 1;
            if !is_slow && trial.slope > 0.0 {
                let step = -trial.error / trial.slope;
                let next = alpha1.plus(Turn::from_radians(step));
                if step.abs() < core::f64::consts::PI && next.sin > 0.0 {
                    alpha1 = next.unit();
                    is_close = trial.error.abs() <= 16.0 * f64::EPSILON;
                    continue;
                }
            }
            let [low, high] = bounds;
            let middle = Turn {
                sin: f64::midpoint(low.sin, high.sin),
                cos: f64::midpoint(low.cos, high.cos),
            };
            alpha1 = middle.unit();
            is_close = false;
            is_last = (low.sin - alpha1.sin).abs() + (low.cos - alpha1.cos) < f64::EPSILON
                || (alpha1.sin - high.sin).abs() + (alpha1.cos - high.cos) < f64::EPSILON;
        };
        let distance = self.b * distance_ratio(trial.epsilon, trial.sigma12, trial.sigma);
        let omega12 = lambda.minus(Turn::from_radians(trial.shift));
        (distance, [alpha1, trial.alpha2], omega12)
    }

    /// Azimuth at the start, close enough for Newton's method; or the solution, for short paths.
    fn first_guess(&self, start: Turn, end: Turn, lambda: Turn, lambda12: f64) -> Guess {
        // Difference and sum of the latitudes.
        let beta12 = end.minus(start);
        let sum = end.plus(start);
        let is_short = beta12.cos >= 0.0 && beta12.sin < 0.5 && end.cos * lambda12 < 0.5;
        let (omega12, stretch) = if is_short {
            let middle = square(start.sin + end.sin);
            let middle = middle / (middle + square(start.cos + end.cos));
            let stretch = Float::sqrt(1.0 + self.ep2 * middle);
            let omega12 = Turn::from_radians(lambda12 / (self.f1 * stretch));
            (omega12, stretch)
        } else {
            (lambda, 1.0)
        };
        // Spherical triangle, with formulas that stay precise for small angles.
        let bend = end.cos * start.sin * square(omega12.sin);
        let mut alpha1 = Turn {
            sin: end.cos * omega12.sin,
            cos: if omega12.cos >= 0.0 {
                beta12.sin + bend / (1.0 + omega12.cos)
            } else {
                sum.sin - bend / (1.0 - omega12.cos)
            },
        };
        let arc = Turn {
            sin: Float::hypot(alpha1.sin, alpha1.cos),
            cos: start.sin * end.sin + start.cos * end.cos * omega12.cos,
        };
        if is_short && arc.sin < self.short {
            // 1 − cos ω.
            let versine = if omega12.cos >= 0.0 {
                square(omega12.sin) / (1.0 + omega12.cos)
            } else {
                1.0 - omega12.cos
            };
            let alpha2 = Turn {
                sin: start.cos * omega12.sin,
                cos: beta12.sin - start.cos * end.sin * versine,
            };
            return Guess::Done {
                arc: arc.to_radians(),
                alpha: [alpha1.unit(), alpha2.unit()],
                stretch,
            };
        }
        let is_nearly_opposite =
            arc.cos < 0.0 && arc.sin < 6.0 * self.n * core::f64::consts::PI * square(start.cos);
        if is_nearly_opposite {
            // Around the opposite point, shortest paths draw an astroid: scaled to 1, its
            // equation has degree 4.
            let epsilon = self.epsilon(Turn {
                sin: 0.0,
                cos: start.sin,
            });
            let a3 = polynomial(&self.a3, epsilon);
            let scale = self.f * start.cos * a3 * core::f64::consts::PI;
            let lambda_left = Float::atan2(-lambda.sin, -lambda.cos);
            let x = lambda_left / scale;
            let y = sum.sin / (scale * start.cos);
            let margin = 1000.0 * Float::sqrt(f64::EPSILON);
            if y > -200.0 * f64::EPSILON && x > -1.0 - margin {
                let sin = (-x).min(1.0);
                let cos = -Float::sqrt(1.0 - square(sin));
                alpha1 = Turn { sin, cos };
            } else {
                let k = astroid(x, y);
                let omega_left = Turn::from_radians(scale * (-x * k / (1.0 + k)));
                let bend = end.cos * start.sin * square(omega_left.sin);
                alpha1 = Turn {
                    sin: end.cos * omega_left.sin,
                    cos: sum.sin - bend / (1.0 + omega_left.cos),
                };
            }
        }
        Guess::Start(if alpha1.sin > 0.0 {
            alpha1.unit()
        } else {
            Turn { sin: 1.0, cos: 0.0 }
        })
    }

    /// Follows the path with this azimuth at the start, to the latitude of the end.
    fn try_azimuth(&self, start: Reduced, end: Reduced, alpha1: Turn, lambda: Turn) -> Trial {
        let (beta1, beta2) = (start.beta, end.beta);
        let alpha1 = if is_zero(beta1.sin) && is_zero(alpha1.cos) {
            Turn {
                cos: -TINY,
                ..alpha1
            }
        } else {
            alpha1
        };
        let alpha0 = equator_azimuth(alpha1, beta1);
        #[allow(clippy::float_cmp)]
        let (is_same, is_opposite) = (
            beta2.cos == beta1.cos,
            beta2.cos == beta1.cos && beta2.sin.abs() == -beta1.sin,
        );
        let alpha2 = Turn {
            sin: if is_same {
                alpha1.sin
            } else {
                alpha0.sin / beta2.cos
            },
            cos: if is_opposite {
                alpha1.cos.abs()
            } else {
                // The most precise of two equal differences.
                let gap = if beta1.cos < -beta1.sin {
                    (beta2.cos - beta1.cos) * (beta1.cos + beta2.cos)
                } else {
                    (beta1.sin - beta2.sin) * (beta1.sin + beta2.sin)
                };
                Float::sqrt(square(alpha1.cos * beta1.cos) + gap) / beta2.cos
            },
        };
        let path = [(beta1, alpha1), (beta2, alpha2)];
        let sigma = path.map(|(beta, alpha)| arc_from_equator(beta, alpha));
        let sigma12 = arc_between(sigma);
        let [omega1, omega2] = path.map(|(beta, alpha)| Turn {
            sin: alpha0.sin * beta.sin,
            cos: alpha.cos * beta.cos,
        });
        let omega12 = omega2.minus(omega1);
        let omega12 = Turn {
            sin: omega12.sin.max(0.0),
            ..omega12
        };
        let epsilon = self.epsilon(alpha0);
        let c3 = self.c3(epsilon);
        let b3 = sine_series(sigma[1], &c3) - sine_series(sigma[0], &c3);
        let shift = -self.f * polynomial(&self.a3, epsilon) * alpha0.sin * (sigma12 + b3);
        let slope = if is_zero(alpha2.cos) {
            -2.0 * self.f1 * start.dn / beta1.sin
        } else {
            let reduced = reduced_length(epsilon, sigma12, sigma, [start.dn, end.dn]);
            reduced * self.f1 / (alpha2.cos * beta2.cos)
        };
        Trial {
            error: omega12.minus(lambda).to_radians() + shift,
            slope,
            alpha2,
            sigma12,
            sigma,
            epsilon,
            shift,
        }
    }

    /// Area between a path, the equator, and the meridians of its ends. `omega12` is the
    /// longitude between them on the sphere, if the path is not a meridian.
    fn area_below(&self, path: [(Turn, Turn); 2], omega12: Option<Turn>) -> f64 {
        let [(beta1, alpha1), (beta2, alpha2)] = path;
        let alpha0 = equator_azimuth(alpha1, beta1);
        let ellipsoid_part = if is_zero(alpha0.cos) || is_zero(alpha0.sin) {
            0.0
        } else {
            let c4 = self.c4(self.epsilon(alpha0));
            let [b1, b2] =
                path.map(|(beta, alpha)| cosine_series(arc_from_equator(beta, alpha), &c4));
            square(self.a) * alpha0.cos * alpha0.sin * self.e2 * (b2 - b1)
        };
        let alpha12 = match omega12 {
            // Precise for small angles.
            Some(omega) if omega.cos > -0.7 && beta2.sin - beta1.sin < 1.75 => {
                let [c1, c2] = [1.0 + beta1.cos, 1.0 + beta2.cos];
                2.0 * Float::atan2(
                    omega.sin * (beta1.sin * c2 + beta2.sin * c1),
                    (1.0 + omega.cos) * (beta1.sin * beta2.sin + c1 * c2),
                )
            }
            _ => {
                let alpha12 = alpha2.minus(alpha1);
                if is_zero(alpha12.sin) && alpha12.cos < 0.0 {
                    // ±180°: the sign depends on the side of the pole.
                    core::f64::consts::PI.copysign(alpha1.cos)
                } else {
                    alpha12.to_radians()
                }
            }
        };
        ellipsoid_part + self.authalic2 * alpha12
    }
}

/// See [`Geodesic::first_guess`].
enum Guess {
    Start(Turn),
    Done {
        arc: f64,
        alpha: [Turn; 2],
        /// Ratio between distances on the ellipsoid and on the sphere of radius b.
        stretch: f64,
    },
}

impl GeodesicLine {
    /// Point at this distance from the start, and azimuth there. The longitude is between −180°
    /// and 180°. NaN if the distance is infinite or NaN.
    ///
    /// ```
    /// use geom_core::Point;
    /// use geom_geo::{Ellipsoid, Geodesic};
    ///
    /// // One point every 500 km, towards the north-east.
    /// let line = Geodesic::new(&Ellipsoid::WGS84).line(Point::new([9.7, 4.05]), 45.0)?;
    /// let points: Vec<_> = (0..4_u8).map(|i| line.position(f64::from(i) * 500e3).0).collect();
    /// assert!(points.windows(2).all(|p| p[0].x() < p[1].x() && p[0].y() < p[1].y()));
    /// # Ok::<(), geom_geo::Error>(())
    /// ```
    #[must_use]
    pub fn position(&self, distance: f64) -> (Point2<f64>, f64) {
        let tau12 = distance / (self.b * (1.0 + self.a1));
        let tau2 = self.tau1.plus(Turn::from_radians(tau12));
        let sigma12 = tau12 + sine_series(tau2, &self.c1p) + self.b11;
        let mut sigma2 = self.sigma1.plus(Turn::from_radians(sigma12));
        let alpha0 = self.alpha0;
        let mut cos_beta2 = Float::hypot(alpha0.sin, alpha0.cos * sigma2.cos);
        if is_zero(cos_beta2) {
            // A pole, reached along a meridian.
            (cos_beta2, sigma2.cos) = (TINY, TINY);
        }
        let omega2 = Turn {
            sin: alpha0.sin * sigma2.sin,
            cos: sigma2.cos,
        };
        let omega12 = omega2.minus(self.omega1).to_radians();
        let b3 = sine_series(sigma2, &self.c3) - self.b31;
        let lambda12 = omega12 + self.a3c * (sigma12 + b3);
        let longitude = normalize_degrees(self.longitude) + normalize_degrees(lambda12 / DEGREE);
        let phi2 = Turn {
            sin: alpha0.cos * sigma2.sin,
            cos: self.f1 * cos_beta2,
        };
        let alpha2 = Turn {
            sin: alpha0.sin,
            cos: alpha0.cos * sigma2.cos,
        };
        let point = Point::new([normalize_degrees(longitude), phi2.to_degrees()]);
        (point, alpha2.to_degrees())
    }
}

/// Coordinates of a point, if they are a place on the Earth.
fn checked(p: Point2<f64>) -> Result<[f64; 2], Error> {
    let [longitude, latitude] = p.to_array();
    if longitude.is_finite() && latitude.abs() <= 90.0 {
        Ok([longitude, latitude])
    } else {
        Err(Error::InvalidCoordinate)
    }
}

/// Whether the shortest way between two longitudes crosses the meridian 0°, which belongs to
/// its east side.
fn crosses_origin(from: f64, to: f64) -> bool {
    let (way, _) = difference(from, to);
    let [from, to] = [from, to].map(|x| centered(x, 360.0));
    if way > 0.0 {
        from < 0.0 && to >= 0.0 || from > 0.0 && is_zero(to)
    } else {
        way < 0.0 && from >= 0.0 && to < 0.0
    }
}

/// Azimuth α₀ where a path crosses the equator: sin α₀ = sin α cos β (Clairaut).
fn equator_azimuth(alpha: Turn, beta: Turn) -> Turn {
    Turn {
        sin: alpha.sin * beta.cos,
        cos: Float::hypot(alpha.cos, alpha.sin * beta.sin),
    }
}

/// Arc σ from the equator to a point of a path: tan β = tan σ cos α.
fn arc_from_equator(beta: Turn, alpha: Turn) -> Turn {
    Turn {
        sin: beta.sin,
        cos: alpha.cos * beta.cos,
    }
    .unit()
}

/// Between 0 and π.
fn arc_between([from, to]: [Turn; 2]) -> f64 {
    let arc = to.minus(from);
    // Never −0.
    Float::atan2(arc.sin.max(0.0) + 0.0, arc.cos)
}

/// `A1 − 1`.
fn a1(epsilon: f64) -> f64 {
    (value(A1, square(epsilon)) + epsilon) / (1.0 - epsilon)
}

/// `A2 − 1`.
fn a2(epsilon: f64) -> f64 {
    (value(A2, square(epsilon)) - epsilon) / (1.0 + epsilon)
}

/// Coefficients of a series of sines, from index 1.
fn powers(rows: &[series::Row; 6], epsilon: f64) -> [f64; 7] {
    let mut c = [0.0; 7];
    let mut power = 1.0;
    for (c, row) in c[1..].iter_mut().zip(rows) {
        power *= epsilon;
        *c = power * value(row, square(epsilon));
    }
    c
}

/// Sum of cᵢ sin(2ix), for i ≥ 1 (Clenshaw).
fn sine_series(x: Turn, c: &[f64]) -> f64 {
    let double = 2.0 * (x.cos - x.sin) * (x.cos + x.sin);
    let next = |(y0, y1), c: &f64| (double * y0 - y1 + c, y0);
    let (y0, _) = c[1..].iter().rev().fold((0.0, 0.0), next);
    2.0 * x.sin * x.cos * y0
}

/// Sum of cᵢ cos((2i + 1)x), for i ≥ 0.
fn cosine_series(x: Turn, c: &[f64]) -> f64 {
    let double = 2.0 * (x.cos - x.sin) * (x.cos + x.sin);
    let next = |(y0, y1), c: &f64| (double * y0 - y1 + c, y0);
    let (y0, y1) = c.iter().rev().fold((0.0, 0.0), next);
    x.cos * (y0 - y1)
}

/// Distance between two points of a path, divided by b.
fn distance_ratio(epsilon: f64, arc: f64, sigma: [Turn; 2]) -> f64 {
    let c1 = powers(&C1, epsilon);
    let b1 = sine_series(sigma[1], &c1) - sine_series(sigma[0], &c1);
    (1.0 + a1(epsilon)) * (arc + b1)
}

/// How far apart two paths are at the end, divided by b, per radian between their azimuths at
/// the start.
fn reduced_length(epsilon: f64, arc: f64, sigma: [Turn; 2], dn: [f64; 2]) -> f64 {
    let (a1, a2) = (a1(epsilon), a2(epsilon));
    let mut c = powers(&C1, epsilon);
    for (c1, c2) in c.iter_mut().zip(powers(&C2, epsilon)) {
        *c1 = (1.0 + a1) * *c1 - (1.0 + a2) * c2;
    }
    let j = (a1 - a2) * arc + (sine_series(sigma[1], &c) - sine_series(sigma[0], &c));
    let [s1, s2] = sigma;
    dn[1] * (s1.cos * s2.sin) - dn[0] * (s1.sin * s2.cos) - s1.cos * s2.cos * j
}

/// Positive root of k⁴ + 2k³ − (x² + y² − 1)k² − 2y²k − y² = 0.
fn astroid(x: f64, y: f64) -> f64 {
    let (p, q) = (square(x), square(y));
    let r = (p + q - 1.0) / 6.0;
    if is_zero(q) && r <= 0.0 {
        return 0.0;
    }
    let s = p * q / 4.0;
    let r3 = r * square(r);
    let discriminant = s * (s + 2.0 * r3);
    let u = if discriminant >= 0.0 {
        let sum = s + r3;
        // The sign that does not cancel.
        let t = Float::cbrt(sum + Float::sqrt(discriminant).copysign(sum));
        r + t + if is_zero(t) { 0.0 } else { square(r) / t }
    } else {
        let angle = Float::atan2(Float::sqrt(-discriminant), -(s + r3));
        r + 2.0 * r * Float::cos(angle / 3.0)
    };
    let v = Float::sqrt(square(u) + q);
    let uv = if u < 0.0 { q / (v - u) } else { u + v };
    let w = (uv - q) / (2.0 * v);
    uv / (Float::sqrt(uv + square(w)) + w)
}
