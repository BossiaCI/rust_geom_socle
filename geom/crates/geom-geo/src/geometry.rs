// SPDX-License-Identifier: MIT OR Apache-2.0
//! Geometries with altitudes and measures (ADR-005).

use alloc::vec::Vec;

use geom_core::num::Scalar;
use geom_core::{Geometry, Point, Point3};

use crate::Error;

/// Coordinates that the points of a geometry have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(missing_docs)] // The names say it all.
pub enum Dims {
    Xy,
    Xyz,
    Xym,
    Xyzm,
}

impl Dims {
    /// X and Y, with or without Z and M.
    #[must_use]
    pub const fn new(has_z: bool, has_m: bool) -> Self {
        match (has_z, has_m) {
            (false, false) => Self::Xy,
            (true, false) => Self::Xyz,
            (false, true) => Self::Xym,
            (true, true) => Self::Xyzm,
        }
    }

    /// Whether points have an altitude.
    #[must_use]
    pub const fn has_z(self) -> bool {
        matches!(self, Self::Xyz | Self::Xyzm)
    }

    /// Whether points have a measure.
    #[must_use]
    pub const fn has_m(self) -> bool {
        matches!(self, Self::Xym | Self::Xyzm)
    }
}

/// Point of a [`GeoGeometry`].
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(missing_docs)] // Usual names.
pub struct GeoCoord<T> {
    pub x: T,
    pub y: T,
    /// Altitude.
    pub z: Option<T>,
    /// Measure along a line, such as a distance or a time.
    pub m: Option<T>,
}

/// Geometry whose points may also have an altitude Z and a measure M.
///
/// The [planar](Self::planar) part is a usual [`Geometry`], to use with any 2D algorithm. Z
/// and M are lists next to it, in the order of [`Geometry::for_each_point`].
///
/// Data sometimes lack Z or M for a few points only: NaN marks them.
///
/// ```
/// use geom_core::{LineString, Point};
/// use geom_geo::{Dims, GeoGeometry};
///
/// let road = LineString::new(vec![Point::new([0.0, 0.0]), Point::new([3.0, 4.0])])?;
/// let altitudes = vec![120.0, 125.0];
/// let road = GeoGeometry::new(road.into(), Some(altitudes), None)?;
/// assert_eq!(road.dims(), Dims::Xyz);
/// assert_eq!(road.coords()[1].z, Some(125.0));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct GeoGeometry<T> {
    planar: Geometry<T>,
    z: Option<Vec<T>>,
    m: Option<Vec<T>>,
}

impl<T> From<Geometry<T>> for GeoGeometry<T> {
    fn from(planar: Geometry<T>) -> Self {
        Self {
            planar,
            z: None,
            m: None,
        }
    }
}

impl<T: Scalar> GeoGeometry<T> {
    /// Adds altitudes and measures to a geometry, one per point.
    ///
    /// # Errors
    ///
    /// [`Error::WrongCount`] if a list does not have one number per point.
    pub fn new(planar: Geometry<T>, z: Option<Vec<T>>, m: Option<Vec<T>>) -> Result<Self, Error> {
        let mut expected = 0;
        planar.for_each_point(&mut |_| expected += 1);
        for list in [&z, &m].into_iter().flatten() {
            let actual = list.len();
            if actual != expected {
                return Err(Error::WrongCount { expected, actual });
            }
        }
        Ok(Self { planar, z, m })
    }

    /// The geometry in the plane, without Z and M.
    #[must_use]
    pub fn planar(&self) -> &Geometry<T> {
        &self.planar
    }

    /// Altitudes.
    #[must_use]
    pub fn z(&self) -> Option<&[T]> {
        self.z.as_deref()
    }

    /// Measures.
    #[must_use]
    pub fn m(&self) -> Option<&[T]> {
        self.m.as_deref()
    }

    /// Planar geometry, altitudes and measures.
    #[must_use]
    pub fn into_parts(self) -> (Geometry<T>, Option<Vec<T>>, Option<Vec<T>>) {
        (self.planar, self.z, self.m)
    }

    /// Coordinates that the points have.
    #[must_use]
    pub fn dims(&self) -> Dims {
        Dims::new(self.z.is_some(), self.m.is_some())
    }

    /// All points.
    #[must_use]
    pub fn coords(&self) -> Vec<GeoCoord<T>> {
        let mut coords = Vec::new();
        self.planar.for_each_point(&mut |p| {
            let at = |list: &Option<Vec<T>>| list.as_ref()?.get(coords.len()).copied();
            let coord = GeoCoord {
                x: p.x(),
                y: p.y(),
                z: at(&self.z),
                m: at(&self.m),
            };
            coords.push(coord);
        });
        coords
    }

    /// All points in space, or `None` without altitudes.
    #[must_use]
    pub fn points_3d(&self) -> Option<Vec<Point3<T>>> {
        let mut altitudes = self.z.as_ref()?.iter();
        let mut points = Vec::with_capacity(altitudes.len());
        self.planar.for_each_point(&mut |p| {
            points.extend(altitudes.next().map(|z| Point::new([p.x(), p.y(), *z])));
        });
        Some(points)
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp)]
mod tests {
    use super::*;
    use alloc::vec;
    use geom_core::{
        Aabb, GeometryCollection, LineString, LinearRing, MultiLineString, MultiPoint,
        MultiPolygon, Polygon,
    };

    /// One geometry of each type, with 1, 2, 5 + 5, 2, 2 + 2 and 5 points.
    fn everything() -> Geometry<f64> {
        let p = |x: f64| Point::new([x, 10.0 * x]);
        let line = |x| LineString::new(vec![p(x), p(x + 1.0)]).unwrap();
        let ring = |x| LinearRing::from_open(Aabb::from_corners(p(x), p(x + 1.0)).corners().into());
        GeometryCollection(vec![
            p(0.0).into(),
            line(1.0).into(),
            Polygon::new(ring(2.0).unwrap(), vec![ring(3.0).unwrap()]).into(),
            MultiPoint(vec![p(4.0), p(5.0)]).into(),
            GeometryCollection(vec![MultiLineString(vec![line(6.0), line(7.0)]).into()]).into(),
            MultiPolygon(vec![
                Polygon::empty(),
                Polygon::new(ring(8.0).unwrap(), vec![]),
            ])
            .into(),
        ])
        .into()
    }

    #[test]
    fn one_altitude_per_point() {
        let count = 24;
        let z: Vec<f64> = (0..count).map(f64::from).collect();
        let m: Vec<f64> = z.iter().map(|z| -z).collect();
        let geometry = GeoGeometry::new(everything(), Some(z.clone()), Some(m)).unwrap();
        assert_eq!(geometry.dims(), Dims::Xyzm);
        let coords = geometry.coords();
        let points = geometry.points_3d().unwrap();
        assert_eq!((coords.len(), points.len()), (24, 24));
        for ((c, p), z) in coords.iter().zip(points).zip(z) {
            assert_eq!((c.z, c.m), (Some(z), Some(-z)));
            assert_eq!(p, Point::new([c.x, c.y, z]));
        }
        assert_eq!(coords[0].x, 0.0);
        assert_eq!(coords[1].x, 1.0);
        assert_eq!(coords[13].x, 4.0);
        assert_eq!(coords[15].x, 6.0);
        assert_eq!(coords[19].x, 8.0);

        for actual in [0, 23, 25] {
            let wrong = GeoGeometry::new(everything(), None, Some(vec![0.0; actual]));
            let expected = 24;
            assert_eq!(wrong, Err(Error::WrongCount { expected, actual }));
        }
        let flat = GeoGeometry::from(everything());
        assert_eq!((flat.dims(), flat.points_3d()), (Dims::Xy, None));
        assert_eq!(flat.coords()[0].z, None);
    }
}
