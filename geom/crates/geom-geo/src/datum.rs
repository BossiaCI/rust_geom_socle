// SPDX-License-Identifier: MIT OR Apache-2.0
//! Datums: how an ellipsoid is placed on the Earth.
//!
//! Formulas of IOGP guidance note 373-7-2, on the methods of the EPSG registry.

use geom_core::num::Float;
use geom_core::{Point3, Vector3};

use crate::math::{DEGREE, Turn, square};
use crate::{Ellipsoid, Error};

const ARC_SECOND: f64 = DEGREE / 3600.0;

impl Ellipsoid {
    /// Position `[x, y, z]` from the center of the ellipsoid, in meters, for a longitude, a
    /// latitude and a height above the ellipsoid.
    ///
    /// The Z axis goes through the north pole, and the X axis through longitude 0. EPSG method
    /// 9602.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidCoordinate`] if the latitude is not between −90° and 90°, or another
    /// coordinate is not finite.
    pub fn to_geocentric(&self, position: Point3<f64>) -> Result<Point3<f64>, Error> {
        let [lon, lat, height] = checked(position)?;
        let (lon, lat) = (Turn::from_degrees(lon), Turn::from_degrees(lat));
        let e2 = self.eccentricity_squared();
        let normal = self.semi_major() / Float::sqrt(1.0 - e2 * square(lat.sin));
        let from_axis = (normal + height) * lat.cos;
        Ok(Point3::new([
            from_axis * lon.cos,
            from_axis * lon.sin,
            (normal * (1.0 - e2) + height) * lat.sin,
        ]))
    }

    /// Longitude, latitude and height of a position given from the center of the ellipsoid.
    ///
    /// # Errors
    ///
    /// [`Error::OutsideDomain`] if the point is closer to the center than a tenth of the
    /// radius: up to three points of the ellipsoid are then below it. Also if a coordinate is
    /// not finite or beyond 10¹² m.
    pub fn from_geocentric(&self, position: Point3<f64>) -> Result<Point3<f64>, Error> {
        let [x, y, z] = position.to_array();
        let from_axis = Float::hypot(x, y);
        let distance = Float::hypot(from_axis, z);
        if !(self.semi_major() / 10.0..=1e12).contains(&distance) {
            return Err(Error::OutsideDomain);
        }
        let (a, b) = (self.semi_major(), self.semi_minor());
        let e2 = self.eccentricity_squared();
        // Bowring: from the latitude on the sphere around the ellipsoid. One step is enough near
        // the ground, and a few ones at any height.
        let mut lat = Turn {
            sin: z,
            cos: from_axis * (1.0 - e2),
        }
        .unit();
        for _ in 0..12 {
            let reduced = Turn {
                sin: b * lat.sin,
                cos: a * lat.cos,
            }
            .unit();
            let next = Turn {
                sin: z + e2 / (1.0 - e2) * b * reduced.sin * square(reduced.sin),
                cos: from_axis - e2 * a * reduced.cos * square(reduced.cos),
            }
            .unit();
            let change = next.minus(lat).sin.abs();
            lat = next;
            if change < 1e-9 {
                break; // The next change would be far below the rounding errors.
            }
        }
        let height =
            from_axis * lat.cos + z * lat.sin - a * Float::sqrt(1.0 - e2 * square(lat.sin));
        let lon = Turn { sin: y, cos: x };
        Ok(Point3::new([lon.to_degrees(), lat.to_degrees(), height]))
    }
}

fn checked(position: Point3<f64>) -> Result<[f64; 3], Error> {
    let [lon, lat, height] = position.to_array();
    if lat.abs() <= 90.0 && lon.is_finite() && height.is_finite() {
        Ok([lon, lat, height])
    } else {
        Err(Error::InvalidCoordinate)
    }
}

/// Change of axes between two datums, with 7 parameters.
///
/// Rotations follow the *position vector* convention, EPSG method 9606, like `+towgs84` of
/// PROJ. The same numbers with the other convention turn the other way: see
/// [`from_coordinate_frame`](Self::from_coordinate_frame).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Helmert {
    /// Along X, Y and Z, in meters.
    pub translation: [f64; 3],
    /// Around X, Y and Z, in seconds of arc.
    pub rotation: [f64; 3],
    /// Difference from 1 of the scale, in parts per million.
    pub scale: f64,
}

impl Helmert {
    /// No change.
    pub const IDENTITY: Self = Self::from_translation([0.0; 3]);

    /// Without rotation nor change of scale: EPSG method 9603. In meters.
    #[must_use]
    pub const fn from_translation(translation: [f64; 3]) -> Self {
        Self {
            translation,
            rotation: [0.0; 3],
            scale: 0.0,
        }
    }

    /// With the *coordinate frame* convention for rotations: EPSG method 9607.
    #[must_use]
    pub const fn from_coordinate_frame(
        translation: [f64; 3],
        [x, y, z]: [f64; 3],
        scale: f64,
    ) -> Self {
        Self {
            translation,
            rotation: [-x, -y, -z],
            scale,
        }
    }

    fn rotation_and_scale(&self) -> (Vector3<f64>, f64) {
        let rotation = Vector3::new(self.rotation.map(|angle| angle * ARC_SECOND));
        (rotation, 1.0 + self.scale * 1e-6)
    }

    /// Position with the axes of the target, from the center of the Earth, in meters.
    #[must_use]
    pub fn apply(&self, position: Point3<f64>) -> Point3<f64> {
        // Angles are tiny: EPSG replaces sines with the angles, and cosines with 1.
        let (r, scale) = self.rotation_and_scale();
        let v = position - Point3::new([0.0; 3]);
        Point3::new(self.translation) + (v + r.cross(v)) * scale
    }

    /// Exact inverse of [`apply`](Self::apply).
    ///
    /// Other software may instead change the signs of the parameters, which is not the same by
    /// a few millimeters for rotations of 5″.
    #[must_use]
    pub fn apply_inverse(&self, position: Point3<f64>) -> Point3<f64> {
        let (r, scale) = self.rotation_and_scale();
        let v = (position - Point3::new(self.translation)) / scale;
        let v = (v - r.cross(v) + r * r.dot(v)) / (1.0 + r.dot(r));
        Point3::new([0.0; 3]) + v
    }
}

/// Ellipsoid, and its place relative to the one of WGS 84.
///
/// The same point of the ground has other coordinates in another datum, by hundreds of
/// meters. The parameters of old datums are known within 1 to 50 m, depending on the country.
///
/// ```
/// use geom_core::Point;
/// use geom_geo::{Datum, Ellipsoid, Helmert};
///
/// // Abidjan 1987, with transformation 1470 of the EPSG registry.
/// let shift = Helmert::from_translation([-124.76, 53.0, 466.79]);
/// let abidjan = Datum::new(Ellipsoid::CLARKE_1880_RGS, shift);
/// let p = abidjan.convert(Point::new([-4.0, 5.3, 0.0]), &Datum::WGS84)?;
/// assert!((p.x() - -3.999_602).abs() < 1e-6 && (p.y() - 5.303_731).abs() < 1e-6);
/// # Ok::<(), geom_geo::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Datum {
    ellipsoid: Ellipsoid,
    to_wgs84: Helmert,
}

impl Datum {
    /// Datum of GPS.
    pub const WGS84: Self = Self::new(Ellipsoid::WGS84, Helmert::IDENTITY);

    /// Datum with the transformation of its positions to WGS 84.
    #[must_use]
    pub const fn new(ellipsoid: Ellipsoid, to_wgs84: Helmert) -> Self {
        Self {
            ellipsoid,
            to_wgs84,
        }
    }

    /// Shape of the Earth in this datum.
    #[must_use]
    pub const fn ellipsoid(&self) -> &Ellipsoid {
        &self.ellipsoid
    }

    /// Transformation of positions to WGS 84.
    #[must_use]
    pub const fn to_wgs84(&self) -> &Helmert {
        &self.to_wgs84
    }

    /// Longitude, latitude and height of a point in another datum.
    ///
    /// Heights are above the ellipsoid of each datum, not above the sea. With an unknown height,
    /// 0 changes the longitude and the latitude by about 10 cm for 1000 m.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidCoordinate`] if the latitude is not between −90° and 90°, or another
    /// coordinate is not finite. [`Error::OutsideDomain`] if the point is close to the center of
    /// the Earth, or beyond 10¹² m.
    pub fn convert(&self, position: Point3<f64>, to: &Self) -> Result<Point3<f64>, Error> {
        if self == to {
            return checked(position).map(Point3::new);
        }
        let center = self.ellipsoid.to_geocentric(position)?;
        let center = to.to_wgs84.apply_inverse(self.to_wgs84.apply(center));
        to.ellipsoid.from_geocentric(center)
    }
}

/// Longitude, latitude and height of a point in another datum, with the abridged formulas of
/// Molodensky: EPSG method 9605.
///
/// They add a correction to the angles, without going through the center of the Earth. The
/// error is up to about 1 m: prefer [`Datum::convert`], unless data come from software with
/// these formulas. The translation is that of the axes, in meters, as in [`Helmert`].
///
/// # Errors
///
/// [`Error::InvalidCoordinate`] if the latitude is not strictly between −90° and 90°, or another
/// coordinate is not finite.
pub fn molodensky(
    position: Point3<f64>,
    from: &Ellipsoid,
    to: &Ellipsoid,
    [dx, dy, dz]: [f64; 3],
) -> Result<Point3<f64>, Error> {
    let [lon, lat, height] = checked(position)?;
    if lat.abs() >= 90.0 {
        return Err(Error::InvalidCoordinate);
    }
    let (l, p) = (Turn::from_degrees(lon), Turn::from_degrees(lat));
    let (a, e2) = (from.semi_major(), from.eccentricity_squared());
    let da = to.semi_major() - a;
    let shape = a * (to.flattening() - from.flattening()) + from.flattening() * da;

    let w = 1.0 - e2 * square(p.sin);
    let normal = a / Float::sqrt(w); // Radius of curvature from west to east,
    let meridian = normal * (1.0 - e2) / w; // and from south to north.
    let east = dy * l.cos - dx * l.sin;
    let outwards = dx * l.cos + dy * l.sin;
    let north = dz * p.cos - outwards * p.sin + 2.0 * shape * p.sin * p.cos;
    let up = outwards * p.cos + dz * p.sin + shape * square(p.sin) - da;
    Ok(Point3::new([
        lon + east / (normal * p.cos) / DEGREE,
        lat + north / meridian / DEGREE,
        height + up,
    ]))
}
