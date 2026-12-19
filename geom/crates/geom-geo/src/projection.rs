// SPDX-License-Identifier: MIT OR Apache-2.0
//! Map projections: from longitudes and latitudes to a plane, and back.
//!
//! Formulas of IOGP guidance note 373-7-2, with the series of C. F. F. Karney, *Transverse
//! Mercator with an accuracy of a few nanometers*, J. Geodesy 85(8), 2011.

use core::f64::consts::FRAC_PI_2;

use geom_core::Point2;
use geom_core::num::Float;

use crate::math::{DEGREE, Turn, difference, is_zero, normalize_degrees, polynomial, square};
use crate::{Ellipsoid, Error};

/// Place on the map of a point of the Earth, for the constructors of [`Projection`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Origin {
    /// Meridian that is vertical on the map, in degrees.
    pub longitude: f64,
    /// In degrees.
    pub latitude: f64,
    /// Scale at this point, or along its meridian or its parallel.
    pub scale: f64,
    /// Coordinates of this point on the map, in meters: they avoid negative numbers.
    pub false_easting: f64,
    #[allow(missing_docs)] // Said above.
    pub false_northing: f64,
}

impl Default for Origin {
    fn default() -> Self {
        Self {
            longitude: 0.0,
            latitude: 0.0,
            scale: 1.0,
            false_easting: 0.0,
            false_northing: 0.0,
        }
    }
}

/// Map projection of an ellipsoid, with coordinates in meters.
///
/// ```
/// use geom_core::Point;
/// use geom_geo::{Ellipsoid, Projection};
///
/// let abidjan = Point::new([-4.0, 5.3]);
/// let utm = Projection::utm(&Ellipsoid::WGS84, 30, true)?;
/// let p = utm.project(abidjan)?;
/// assert!((p.x() - 389_192.0).abs() < 0.1 && (p.y() - 585_915.3).abs() < 0.1);
/// let back = utm.unproject(p)?;
/// assert!((back.x() - -4.0).abs() < 1e-12 && (back.y() - 5.3).abs() < 1e-12);
/// # Ok::<(), geom_geo::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projection {
    kind: Kind,
    eccentricity: f64,
    origin: Origin,
    /// Whether axes go to the west and to the south.
    is_south_oriented: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Mercator {
        /// Equatorial radius, with the scale.
        radius: f64,
    },
    TransverseMercator {
        series: Series,
        /// Rectifying latitude of the origin.
        start: f64,
    },
    Lambert {
        /// Angle on the map for one of longitude: positive if the north pole is the center.
        ratio: f64,
        /// From the center to the parallel of the origin. Same sign as `ratio`.
        radius: f64,
        /// Isometric latitude of the origin.
        start: f64,
    },
    Equirectangular {
        series: Series,
        start: f64,
        /// Radius of the parallel with a true scale.
        radius: f64,
    },
}

impl Projection {
    /// Mercator, on the ellipsoid: EPSG method 9804. The latitude of the origin must be 0.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidProjection`] if a parameter is out of range.
    pub fn mercator(ellipsoid: &Ellipsoid, origin: Origin) -> Result<Self, Error> {
        if !is_zero(origin.latitude) {
            return Err(Error::InvalidProjection);
        }
        let radius = ellipsoid.semi_major() * origin.scale;
        Self::new(ellipsoid, Kind::Mercator { radius }, origin)
    }

    /// Mercator as if WGS 84 were a sphere: EPSG method 1024, for the tiles of web maps.
    ///
    /// ```
    /// use geom_core::Point;
    /// use geom_geo::Projection;
    ///
    /// let corner = Projection::web_mercator().project(Point::new([180.0, 0.0]))?;
    /// assert!((corner.x() - 20_037_508.342_789).abs() < 1e-5);
    /// # Ok::<(), geom_geo::Error>(())
    /// ```
    #[must_use]
    pub fn web_mercator() -> Self {
        Self {
            kind: Kind::Mercator {
                radius: Ellipsoid::WGS84.semi_major(),
            },
            eccentricity: 0.0,
            origin: Origin::default(),
            is_south_oriented: false,
        }
    }

    /// Transverse Mercator, also called Gauss-Krüger: EPSG method 9807.
    ///
    /// For zones that go from north to south. The error is below 5 nm up to 40° from the central
    /// meridian, then up to 10 µm at 60°, which is the limit.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidProjection`] if a parameter is out of range.
    pub fn transverse_mercator(ellipsoid: &Ellipsoid, origin: Origin) -> Result<Self, Error> {
        let series = Series::new(ellipsoid);
        let start = series.rectifying(conformal(origin.latitude, eccentricity(ellipsoid)));
        Self::new(
            ellipsoid,
            Kind::TransverseMercator { series, start },
            origin,
        )
    }

    /// Transverse Mercator with axes to the west and to the south: EPSG method 9808, for South
    /// Africa and Namibia.
    ///
    /// The first coordinate is then the one to the west. False coordinates are added to these.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidProjection`] if a parameter is out of range.
    pub fn transverse_mercator_south(ellipsoid: &Ellipsoid, origin: Origin) -> Result<Self, Error> {
        Ok(Self {
            is_south_oriented: true,
            ..Self::transverse_mercator(ellipsoid, origin)?
        })
    }

    /// Universal Transverse Mercator: a zone from 1 to 60, and a side of the equator.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidProjection`] if the zone does not exist.
    pub fn utm(ellipsoid: &Ellipsoid, zone: u8, is_north: bool) -> Result<Self, Error> {
        if !(1..=60).contains(&zone) {
            return Err(Error::InvalidProjection);
        }
        let origin = Origin {
            longitude: f64::from(zone) * 6.0 - 183.0,
            latitude: 0.0,
            scale: 0.9996,
            false_easting: 500_000.0,
            false_northing: if is_north { 0.0 } else { 10_000_000.0 },
        };
        Self::transverse_mercator(ellipsoid, origin)
    }

    /// Conformal conic projection of Lambert with one standard parallel, that of the origin:
    /// EPSG method 9801.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidProjection`] if a parameter is out of range, or the latitude of the
    /// origin is 0: use [`mercator`](Self::mercator) there.
    pub fn lambert(ellipsoid: &Ellipsoid, origin: Origin) -> Result<Self, Error> {
        let parallels = [origin.latitude; 2];
        Self::lambert_2sp(ellipsoid, origin, parallels)
    }

    /// Conformal conic projection of Lambert with two standard parallels, where the scale is
    /// that of the origin, usually 1: EPSG method 9802.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidProjection`] if a parameter is out of range, or if the parallels are
    /// opposite: use [`mercator`](Self::mercator) then.
    pub fn lambert_2sp(
        ellipsoid: &Ellipsoid,
        origin: Origin,
        parallels: [f64; 2],
    ) -> Result<Self, Error> {
        if !parallels.iter().all(|lat| lat.abs() < 90.0) {
            return Err(Error::InvalidProjection);
        }
        let e = eccentricity(ellipsoid);
        let [first, second] = parallels;
        let radius = parallels.map(|lat| parallel_radius(ellipsoid, lat));
        let isometric = |lat: f64| Float::asinh(conformal(lat, e));
        // Below this gap, the difference has fewer digits than the value in the middle.
        let ratio = if (second - first).abs() < 1e-4 {
            Turn::from_degrees(f64::midpoint(first, second)).sin
        } else {
            Float::ln(radius[0] / radius[1]) / (isometric(second) - isometric(first))
        };
        if origin.latitude.abs() >= 90.0 || !(1e-6..1.0).contains(&ratio.abs()) {
            return Err(Error::InvalidProjection);
        }
        let start = isometric(origin.latitude);
        let shrink = Float::exp(-ratio * (start - isometric(first)));
        let kind = Kind::Lambert {
            ratio,
            radius: origin.scale * radius[0] / ratio * shrink,
            start,
        };
        Self::new(ellipsoid, kind, origin)
    }

    /// Equidistant cylindrical projection: EPSG method 1028, or 1029 for a sphere.
    ///
    /// Distances are right along meridians, and along the parallel of the given latitude. The
    /// scale of the origin applies to both coordinates.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidProjection`] if a parameter is out of range.
    pub fn equirectangular(
        ellipsoid: &Ellipsoid,
        origin: Origin,
        true_scale_latitude: f64,
    ) -> Result<Self, Error> {
        if !(-89.9..=89.9).contains(&true_scale_latitude) {
            return Err(Error::InvalidProjection);
        }
        let series = Series::new(ellipsoid);
        let kind = Kind::Equirectangular {
            series,
            start: series.rectifying(conformal(origin.latitude, eccentricity(ellipsoid))),
            radius: parallel_radius(ellipsoid, true_scale_latitude) * origin.scale,
        };
        Self::new(ellipsoid, kind, origin)
    }

    fn new(ellipsoid: &Ellipsoid, kind: Kind, origin: Origin) -> Result<Self, Error> {
        let is_valid = origin.latitude.abs() <= 90.0
            && origin.longitude.abs() <= 360.0
            && (1e-3..=1e3).contains(&origin.scale)
            && origin.false_easting.abs() <= 1e9
            && origin.false_northing.abs() <= 1e9;
        if !is_valid {
            return Err(Error::InvalidProjection);
        }
        Ok(Self {
            kind,
            eccentricity: eccentricity(ellipsoid),
            origin,
            is_south_oriented: false,
        })
    }

    /// Position on the map of a longitude and a latitude in degrees.
    ///
    /// # Errors
    ///
    /// - [`Error::InvalidCoordinate`] if the latitude is not between −90° and 90°, or the
    ///   longitude is not finite.
    /// - [`Error::OutsideDomain`] if this point is not on the map: a pole that is at infinity,
    ///   or, for transverse Mercator, more than 60° from the central meridian.
    pub fn project(&self, position: Point2<f64>) -> Result<Point2<f64>, Error> {
        let [lon, lat] = position.to_array();
        if !(lat.abs() <= 90.0 && lon.is_finite()) {
            return Err(Error::InvalidCoordinate);
        }
        let (lon, rest) = difference(self.origin.longitude, lon);
        let is_at_pole = lat.abs() >= 90.0;
        let tangent = conformal(lat, self.eccentricity);
        let [x, y] = match &self.kind {
            Kind::Mercator { .. } if is_at_pole => return Err(Error::OutsideDomain),
            Kind::Mercator { radius } => [
                (lon + rest) * DEGREE * radius,
                Float::asinh(tangent) * radius,
            ],
            Kind::TransverseMercator { series, start } => {
                if lon.abs() > TRANSVERSE_LIMIT {
                    return Err(Error::OutsideDomain);
                }
                let lon = Turn::from_degrees_sum(lon, rest);
                let on_sphere = Complex {
                    re: Float::atan2(tangent, lon.cos),
                    im: Float::asinh(lon.sin / Float::hypot(tangent, lon.cos)),
                };
                let z = on_sphere.plus(series.forward(on_sphere));
                let radius = series.radius * self.origin.scale;
                [z.im * radius, (z.re - start) * radius]
            }
            Kind::Lambert {
                ratio,
                radius,
                start,
            } => {
                // One of the poles is the center of the map.
                if is_at_pole && (lat > 0.0) != (*ratio > 0.0) {
                    return Err(Error::OutsideDomain);
                }
                let shrink = Float::exp(-ratio * (Float::asinh(tangent) - start));
                let (sin, cos) = Float::sin_cos((lon + rest) * DEGREE * ratio);
                [radius * shrink * sin, radius * (1.0 - shrink * cos)]
            }
            Kind::Equirectangular {
                series,
                start,
                radius,
            } => [
                (lon + rest) * DEGREE * radius,
                (series.rectifying(tangent) - start) * series.radius * self.origin.scale,
            ],
        };
        let side = if self.is_south_oriented { -1.0 } else { 1.0 };
        Ok(Point2::new([
            self.origin.false_easting + side * x,
            self.origin.false_northing + side * y,
        ]))
    }

    /// Longitude, between −180° and 180°, and latitude of a position on the map.
    ///
    /// # Errors
    ///
    /// [`Error::OutsideDomain`] if [`project`](Self::project) never gives this position.
    pub fn unproject(&self, position: Point2<f64>) -> Result<Point2<f64>, Error> {
        let [x, y] = position.to_array();
        let side = if self.is_south_oriented { -1.0 } else { 1.0 };
        let x = side * (x - self.origin.false_easting);
        let y = side * (y - self.origin.false_northing);
        // A point on the edge of the map may be just outside, after rounding.
        let within = |value: f64, limit: f64| {
            if value.abs() <= limit * (1.0 + 1e-12) {
                Ok(value.clamp(-limit, limit))
            } else {
                Err(Error::OutsideDomain)
            }
        };
        let (lon, tangent) = match &self.kind {
            Kind::Mercator { radius } => {
                let lat = within(y / radius, ISOMETRIC_LIMIT)?;
                (within(x / radius / DEGREE, 180.0)?, Float::sinh(lat))
            }
            Kind::TransverseMercator { series, start } => {
                let radius = series.radius * self.origin.scale;
                let z = Complex {
                    re: within(y / radius + start, FRAC_PI_2)?,
                    im: within(x / radius, 2.0)?, // Avoids huge numbers in the series.
                };
                let on_sphere = z.plus(series.inverse(z));
                let (sin, cos) = Float::sin_cos(on_sphere.re);
                let across = Float::sinh(on_sphere.im);
                let lon = Turn { sin: across, cos }.to_degrees();
                let lon = within(lon, TRANSVERSE_LIMIT).or_else(|e| {
                    // All longitudes meet at the poles.
                    if Float::hypot(across, cos) < 1e-9 {
                        Ok(0.0)
                    } else {
                        Err(e)
                    }
                })?;
                (lon, sin / Float::hypot(across, cos).max(1e-100))
            }
            Kind::Lambert {
                ratio,
                radius,
                start,
            } => {
                let (right, up) = (x / radius, 1.0 - y / radius);
                let shrink = Float::hypot(right, up);
                let lon = Float::atan2(right, up) / ratio / DEGREE;
                let lat = start - Float::ln(shrink.max(1e-100)) / ratio;
                let is_center = lat.abs() > ISOMETRIC_LIMIT && (lat > 0.0) == (*ratio > 0.0);
                let lat = if is_center {
                    ISOMETRIC_LIMIT.copysign(lat)
                } else {
                    within(lat, ISOMETRIC_LIMIT)?
                };
                (within(lon, 180.0)?, Float::sinh(lat))
            }
            Kind::Equirectangular {
                series,
                start,
                radius,
            } => {
                let lat = within(y / (series.radius * self.origin.scale) + start, FRAC_PI_2)?;
                let lat = lat + series.inverse(Complex { re: lat, im: 0.0 }).re;
                let (sin, cos) = Float::sin_cos(lat);
                (within(x / radius / DEGREE, 180.0)?, sin / cos.max(1e-100))
            }
        };
        let lat = Turn {
            sin: geodetic(tangent, self.eccentricity),
            cos: 1.0,
        };
        Ok(Point2::new([
            normalize_degrees(self.origin.longitude + lon),
            lat.to_degrees(),
        ]))
    }
}

/// Farthest longitude from the central meridian of transverse Mercator, in degrees.
const TRANSVERSE_LIMIT: f64 = 60.0;

/// No latitude but 90° has a larger isometric latitude.
const ISOMETRIC_LIMIT: f64 = 40.0;

/// Zone of [`Projection::utm`] for a longitude, between 1 and 60: zones have a width of 6°.
///
/// Norway and Svalbard have larger ones, which this function does not know.
///
/// # Errors
///
/// [`Error::InvalidCoordinate`] if the longitude is not finite.
pub fn utm_zone(longitude: f64) -> Result<u8, Error> {
    if !longitude.is_finite() {
        return Err(Error::InvalidCoordinate);
    }
    let zone = Float::floor((normalize_degrees(longitude) + 180.0) / 6.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Between 0 and 60.
    let zone = zone as u8;
    Ok(zone % 60 + 1)
}

// --- Latitudes ----------------------------------------------------------------------------

fn eccentricity(ellipsoid: &Ellipsoid) -> f64 {
    Float::sqrt(ellipsoid.eccentricity_squared())
}

/// Radius of the circle that a latitude makes around the axis.
fn parallel_radius(ellipsoid: &Ellipsoid, lat: f64) -> f64 {
    let lat = Turn::from_degrees(lat);
    let w = 1.0 - ellipsoid.eccentricity_squared() * square(lat.sin);
    ellipsoid.semi_major() * lat.cos / Float::sqrt(w)
}

/// `sinh(e atanh(e sin(φ)))`, for the tangent of a latitude φ.
fn correction(tangent: f64, e: f64) -> f64 {
    let sin = tangent / Float::hypot(1.0, tangent);
    Float::sinh(e * Float::atanh(e * sin))
}

fn conformal_tangent(tangent: f64, e: f64) -> f64 {
    let c = correction(tangent, e);
    Float::hypot(1.0, c) * tangent - c * Float::hypot(1.0, tangent)
}

/// Tangent of the conformal latitude: the latitude on a sphere with the same angles between
/// lines. Finite at the poles.
fn conformal(lat: f64, e: f64) -> f64 {
    let lat = Turn::from_degrees(lat);
    conformal_tangent(lat.sin / lat.cos.max(1e-100), e)
}

/// Inverse of [`conformal_tangent`], by the method of Newton.
fn geodetic(conformal: f64, e: f64) -> f64 {
    let e2m = 1.0 - square(e);
    // Close to the poles, the ratio of both tangents does not change.
    let mut t = if conformal.abs() > 70.0 {
        conformal * Float::exp(e * Float::atanh(e))
    } else {
        conformal / e2m
    };
    if conformal.abs() > 1e10 {
        return t;
    }
    for _ in 0..5 {
        let c = conformal_tangent(t, e);
        let step = (conformal - c) * (1.0 + e2m * square(t))
            / (e2m * Float::hypot(1.0, t) * Float::hypot(1.0, c));
        t += step;
        if step.abs() < 1e-9 * t.abs().max(1.0) {
            break; // The error is now about the square of this step.
        }
    }
    t
}

// --- Series of Krüger ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct Complex {
    re: f64,
    im: f64,
}

impl Complex {
    fn plus(self, other: Self) -> Self {
        Self {
            re: self.re + other.re,
            im: self.im + other.im,
        }
    }

    fn times(self, other: Self) -> Self {
        Self {
            re: self.re * other.re - self.im * other.im,
            im: self.re * other.im + self.im * other.re,
        }
    }
}

/// From the conformal latitude to the rectifying one, proportional to the distance from the
/// equator, and back. Also holds for complex numbers, which gives transverse Mercator.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Series {
    /// Of a circle as long as a meridian.
    radius: f64,
    forward: [f64; 6],
    inverse: [f64; 6],
}

impl Series {
    /// Equations 14, 35 and 36 of Karney, where `n` is the third flattening.
    fn new(ellipsoid: &Ellipsoid) -> Self {
        let f = ellipsoid.flattening();
        let n = f / (2.0 - f);
        // Coefficients of a power of n, and of the next ones.
        let term = |power: i32, c: &[[f64; 2]]| {
            let sum = c.iter().rev().fold(0.0, |sum, [p, q]| sum * n + p / q);
            sum * (0..power).fold(1.0, |product, _| product * n)
        };
        Self {
            radius: ellipsoid.semi_major() / (1.0 + n)
                * polynomial(&[1.0 / 256.0, 1.0 / 64.0, 1.0 / 4.0, 1.0], n * n),
            forward: [
                term(
                    1,
                    &[
                        [1.0, 2.0],
                        [-2.0, 3.0],
                        [5.0, 16.0],
                        [41.0, 180.0],
                        [-127.0, 288.0],
                        [7891.0, 37_800.0],
                    ],
                ),
                term(
                    2,
                    &[
                        [13.0, 48.0],
                        [-3.0, 5.0],
                        [557.0, 1440.0],
                        [281.0, 630.0],
                        [-1_983_433.0, 1_935_360.0],
                    ],
                ),
                term(
                    3,
                    &[
                        [61.0, 240.0],
                        [-103.0, 140.0],
                        [15_061.0, 26_880.0],
                        [167_603.0, 181_440.0],
                    ],
                ),
                term(
                    4,
                    &[
                        [49_561.0, 161_280.0],
                        [-179.0, 168.0],
                        [6_601_661.0, 7_257_600.0],
                    ],
                ),
                term(5, &[[34_729.0, 80_640.0], [-3_418_889.0, 1_995_840.0]]),
                term(6, &[[212_378_941.0, 319_334_400.0]]),
            ],
            inverse: [
                term(
                    1,
                    &[
                        [-1.0, 2.0],
                        [2.0, 3.0],
                        [-37.0, 96.0],
                        [1.0, 360.0],
                        [81.0, 512.0],
                        [-96_199.0, 604_800.0],
                    ],
                ),
                term(
                    2,
                    &[
                        [-1.0, 48.0],
                        [-1.0, 15.0],
                        [437.0, 1440.0],
                        [-46.0, 105.0],
                        [1_118_711.0, 3_870_720.0],
                    ],
                ),
                term(
                    3,
                    &[
                        [-17.0, 480.0],
                        [37.0, 840.0],
                        [209.0, 4480.0],
                        [-5569.0, 90_720.0],
                    ],
                ),
                term(
                    4,
                    &[
                        [-4397.0, 161_280.0],
                        [11.0, 504.0],
                        [830_251.0, 7_257_600.0],
                    ],
                ),
                term(5, &[[-4583.0, 161_280.0], [108_847.0, 3_991_680.0]]),
                term(6, &[[-20_648_693.0, 638_668_800.0]]),
            ],
        }
    }

    fn forward(&self, z: Complex) -> Complex {
        sum_of_sines(&self.forward, z)
    }

    fn inverse(&self, z: Complex) -> Complex {
        sum_of_sines(&self.inverse, z)
    }

    /// Rectifying latitude for the tangent of a conformal latitude.
    fn rectifying(&self, tangent: f64) -> f64 {
        let re = Float::atan(tangent);
        re + self.forward(Complex { re, im: 0.0 }).re
    }
}

/// `Σ c[j] sin(2 (j + 1) z)` (Clenshaw).
fn sum_of_sines(c: &[f64; 6], z: Complex) -> Complex {
    let (sin, cos) = Float::sin_cos(2.0 * z.re);
    let (sinh, cosh) = (Float::sinh(2.0 * z.im), Float::cosh(2.0 * z.im));
    let twice_cosine = Complex {
        re: 2.0 * cos * cosh,
        im: -2.0 * sin * sinh,
    };
    let mut last = [Complex { re: 0.0, im: 0.0 }; 2];
    for c in c.iter().rev() {
        let next = last[0].times(twice_cosine);
        let next = Complex {
            re: next.re - last[1].re + c,
            im: next.im - last[1].im,
        };
        last = [next, last[0]];
    }
    last[0].times(Complex {
        re: sin * cosh,
        im: cos * sinh,
    })
}
