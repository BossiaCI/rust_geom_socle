// SPDX-License-Identifier: MIT OR Apache-2.0
//! Coordinate reference systems, by their code in the EPSG registry.

use geom_core::{Geometry, Point2, Point3};

use crate::{Datum, Ellipsoid, Error, Helmert, Origin, Projection};

#[rustfmt::skip]
mod tables;

struct Geographic {
    code: u32,
    name: &'static str,
    ellipsoid: Ellipsoid,
    /// Default transformation to WGS 84, or 0.
    shift: u32,
}

struct Shift {
    code: u32,
    /// Code of the geographic system.
    source: u32,
    translation: [f64; 3],
    rotation: [f64; 3],
    scale: f64,
    accuracy: Option<f64>,
    area: &'static str,
}

struct Projected {
    code: u32,
    name: &'static str,
    /// Code of the geographic system.
    base: u32,
    method: Method,
    /// Longitude, latitude, scale, false easting and northing.
    origin: [f64; 5],
    /// Length in meters.
    unit: f64,
}

enum Method {
    Transverse,
    TransverseSouth,
    Lambert1,
    /// With the standard parallels.
    Lambert2([f64; 2]),
}

/// Transformation of a datum to WGS 84, in the EPSG registry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DatumShift {
    /// Code of the transformation.
    pub code: u32,
    /// Country or region where it holds.
    pub area: &'static str,
    /// Usual error, in meters, if known.
    pub accuracy: Option<f64>,
    /// Parameters.
    pub helmert: Helmert,
}

impl From<&Shift> for DatumShift {
    fn from(shift: &Shift) -> Self {
        Self {
            code: shift.code,
            area: shift.area,
            accuracy: shift.accuracy,
            helmert: Helmert {
                translation: shift.translation,
                rotation: shift.rotation,
                scale: shift.scale,
            },
        }
    }
}

/// Coordinate reference system: meaning of the coordinates of a map or a file.
///
/// Known ones are those used in Africa, and WGS 84 with its projections for the whole world:
///
/// - longitudes and latitudes: 4326 (WGS 84), 4209 (Arc 1950) and 90 others;
/// - maps of the world: 3857 (web maps), 3395 (Mercator), 4087 (equirectangular);
/// - UTM zones of WGS 84: 32601 to 32660 to the north, 32701 to 32760 to the south;
/// - more than 200 national maps.
///
/// Coordinates are always in the order `x`, `y`: longitude then latitude, east then north, as
/// in `GeoJSON`, whatever the official order is. The exceptions are the systems *Lo* of southern
/// Africa, whose axes go to the west then to the south.
///
/// The parameters are those of the EPSG Geodetic Parameter Dataset, owned by IOGP, under its
/// [terms of use](https://epsg.org/terms-of-use.html), and without any warranty.
///
/// ```
/// use geom_core::Point;
/// use geom_geo::Crs;
///
/// // From an old map of Côte d'Ivoire, zone 30, to GPS coordinates.
/// let map = Crs::from_epsg(2041)?;
/// assert_eq!(map.name(), "Abidjan 1987 / UTM zone 30N");
/// let p = map.convert(Point::new([389_200.0, 585_500.0]), &Crs::WGS84)?;
/// assert!((p.x() - -3.999_5).abs() < 1e-3 && (p.y() - 5.301_2).abs() < 1e-3);
/// # Ok::<(), geom_geo::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crs {
    code: u32,
    name: &'static str,
    /// Code of the geographic system: 0 if it has none.
    base: u32,
    ellipsoid: Ellipsoid,
    shift: Option<Helmert>,
    projection: Option<Projection>,
    unit: f64,
}

impl Crs {
    /// Longitudes and latitudes of GPS. EPSG 4326.
    pub const WGS84: Self = Self {
        code: 4326,
        name: "WGS 84",
        base: 4326,
        ellipsoid: Ellipsoid::WGS84,
        shift: Some(Helmert::IDENTITY),
        projection: None,
        unit: 1.0,
    };

    /// System that is not in the registry. With longitudes and latitudes in degrees if there is
    /// no projection, or in meters.
    #[must_use]
    pub const fn new(datum: Datum, projection: Option<Projection>) -> Self {
        Self {
            code: 0,
            name: "",
            base: 0,
            ellipsoid: *datum.ellipsoid(),
            shift: Some(*datum.to_wgs84()),
            projection,
            unit: 1.0,
        }
    }

    /// System with this code in the EPSG registry.
    ///
    /// Its transformation to WGS 84 is that for the largest area, which may be a compromise
    /// between several countries: see [`shifts`](Self::shifts) for others.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownCrs`] if it is not among the known ones.
    pub fn from_epsg(code: u32) -> Result<Self, Error> {
        let world = |name, projection| {
            Ok(Self {
                code,
                name,
                projection: Some(projection),
                ..Self::WGS84
            })
        };
        match code {
            4326 => return Ok(Self::WGS84),
            3857 => return world("WGS 84 / Pseudo-Mercator", Projection::web_mercator()),
            3395 => {
                let projection = Projection::mercator(&Ellipsoid::WGS84, Origin::default())?;
                return world("WGS 84 / World Mercator", projection);
            }
            4087 => {
                let origin = Origin::default();
                let projection = Projection::equirectangular(&Ellipsoid::WGS84, origin, 0.0)?;
                return world("WGS 84 / World Equidistant Cylindrical", projection);
            }
            32_601..=32_660 | 32_701..=32_760 => {
                let is_north = code < 32_700;
                let zone = u8::try_from(code % 100).map_err(|_| Error::UnknownCrs)?;
                let projection = Projection::utm(&Ellipsoid::WGS84, zone, is_north)?;
                let name = if is_north {
                    "WGS 84 / UTM, northern hemisphere"
                } else {
                    "WGS 84 / UTM, southern hemisphere"
                };
                return world(name, projection);
            }
            _ => {}
        }
        if let Ok(i) = tables::PROJECTED.binary_search_by_key(&code, |p| p.code) {
            let projected = &tables::PROJECTED[i];
            let base = Self::from_epsg(projected.base)?;
            let [longitude, latitude, scale, false_easting, false_northing] = projected.origin;
            let origin = Origin {
                longitude,
                latitude,
                scale,
                false_easting,
                false_northing,
            };
            let shape = &base.ellipsoid;
            let projection = match projected.method {
                Method::Transverse => Projection::transverse_mercator(shape, origin),
                Method::TransverseSouth => Projection::transverse_mercator_south(shape, origin),
                Method::Lambert1 => Projection::lambert(shape, origin),
                Method::Lambert2(parallels) => Projection::lambert_2sp(shape, origin, parallels),
            }?;
            return Ok(Self {
                code,
                name: projected.name,
                projection: Some(projection),
                unit: projected.unit,
                ..base
            });
        }
        let found = tables::GEOGRAPHIC.binary_search_by_key(&code, |g| g.code);
        let geographic = &tables::GEOGRAPHIC[found.map_err(|_| Error::UnknownCrs)?];
        let shift = tables::SHIFTS.iter().find(|s| s.code == geographic.shift);
        Ok(Self {
            code,
            name: geographic.name,
            base: code,
            ellipsoid: geographic.ellipsoid,
            shift: shift.map(|s| DatumShift::from(s).helmert),
            projection: None,
            unit: 1.0,
        })
    }

    /// Codes that [`from_epsg`](Self::from_epsg) knows, without order.
    pub fn epsg_codes() -> impl Iterator<Item = u32> {
        let geographic = tables::GEOGRAPHIC.iter().map(|g| g.code);
        let projected = tables::PROJECTED.iter().map(|p| p.code);
        let world = [3857, 3395, 4087].into_iter();
        let utm = (32_601..=32_660).chain(32_701..=32_760);
        geographic.chain(projected).chain(world).chain(utm)
    }

    /// Code in the EPSG registry.
    #[must_use]
    pub const fn code(&self) -> Option<u32> {
        if self.code == 0 {
            None
        } else {
            Some(self.code)
        }
    }

    /// Name in the EPSG registry. Empty for a system that is not there.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Shape of the Earth in this system.
    #[must_use]
    pub const fn ellipsoid(&self) -> &Ellipsoid {
        &self.ellipsoid
    }

    /// Projection of a map. `None` if coordinates are longitudes and latitudes.
    #[must_use]
    pub const fn projection(&self) -> Option<&Projection> {
        self.projection.as_ref()
    }

    /// Length in meters of the unit of a map, such as 0.3048 for feet.
    #[must_use]
    pub const fn unit(&self) -> f64 {
        self.unit
    }

    /// Transformations to WGS 84 of the registry for this system, by area.
    ///
    /// ```
    /// use geom_geo::Crs;
    ///
    /// let crs = Crs::from_epsg(20935)?; // Arc 1950, zone 35 south.
    /// let zambia = crs.shifts().find(|s| s.area == "Zambia").unwrap();
    /// assert_eq!(zambia.accuracy, Some(41.0));
    /// let crs = crs.with_shift(zambia.helmert);
    /// # Ok::<(), geom_geo::Error>(())
    /// ```
    pub fn shifts(&self) -> impl Iterator<Item = DatumShift> + use<> {
        let base = self.base;
        let shifts = tables::SHIFTS.iter().filter(move |s| s.source == base);
        shifts.map(DatumShift::from)
    }

    /// Same system with another transformation to WGS 84.
    #[must_use]
    pub const fn with_shift(self, to_wgs84: Helmert) -> Self {
        Self {
            shift: Some(to_wgs84),
            ..self
        }
    }

    /// Longitude and latitude in degrees, on the ellipsoid of this system.
    ///
    /// # Errors
    ///
    /// [`Error::OutsideDomain`] if the point is not on the map, and
    /// [`Error::InvalidCoordinate`] if it has no meaning.
    pub fn to_geographic(&self, p: Point2<f64>) -> Result<Point2<f64>, Error> {
        if let Some(projection) = &self.projection {
            projection.unproject(p.map(|x| x * self.unit))
        } else if p.y().abs() <= 90.0 && p.x().is_finite() {
            Ok(p)
        } else {
            Err(Error::InvalidCoordinate)
        }
    }

    /// Inverse of [`to_geographic`](Self::to_geographic).
    ///
    /// # Errors
    ///
    /// [`Error::OutsideDomain`] if the point is not on the map, and
    /// [`Error::InvalidCoordinate`] if it has no meaning.
    pub fn from_geographic(&self, p: Point2<f64>) -> Result<Point2<f64>, Error> {
        if let Some(projection) = &self.projection {
            Ok(projection.project(p)?.map(|x| x / self.unit))
        } else if p.y().abs() <= 90.0 && p.x().is_finite() {
            Ok(p)
        } else {
            Err(Error::InvalidCoordinate)
        }
    }

    /// Same point in another system. It is supposed to be at a height of 0.
    ///
    /// # Errors
    ///
    /// - [`Error::UnknownShift`] if the datums differ, and the registry does not say how to
    ///   change one of them to WGS 84: see [`with_shift`](Self::with_shift).
    /// - [`Error::OutsideDomain`] if the point is not on one of the maps, and
    ///   [`Error::InvalidCoordinate`] if it has no meaning.
    pub fn convert(&self, p: Point2<f64>, to: &Self) -> Result<Point2<f64>, Error> {
        let p = self.to_geographic(p)?;
        let is_same =
            self.base == to.base && self.ellipsoid == to.ellipsoid && self.shift == to.shift;
        if is_same {
            return to.from_geographic(p);
        }
        let datum = |crs: &Self| {
            let shift = crs.shift.ok_or(Error::UnknownShift)?;
            Ok(Datum::new(crs.ellipsoid, shift))
        };
        let p = datum(self)?.convert(Point3::new([p.x(), p.y(), 0.0]), &datum(to)?)?;
        to.from_geographic(Point2::new([p.x(), p.y()]))
    }

    /// Same geometry in another system: see [`convert`](Self::convert).
    ///
    /// Only points are converted. A long straight side in one system is a curve in the other
    /// one: add points to it before, if this matters.
    ///
    /// # Errors
    ///
    /// Those of [`convert`](Self::convert), for the first point with one.
    pub fn convert_geometry(
        &self,
        geometry: &Geometry<f64>,
        to: &Self,
    ) -> Result<Geometry<f64>, Error> {
        geometry.try_map_points(&mut |p| self.convert(p, to))
    }
}
