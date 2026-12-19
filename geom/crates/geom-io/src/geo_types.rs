// SPDX-License-Identifier: MIT OR Apache-2.0
//! Conversions from and to the types of `geo-types`.
//!
//! ```
//! use geom_core::Geometry;
//! use geom_io::geo_types::{FromGeoTypes, ToGeoTypes};
//!
//! let line = geo_types::LineString::from(vec![(0.0, 0.0), (1.0, 2.0)]);
//! let theirs = geo_types::Geometry::from(line);
//! let ours = Geometry::from_geo_types(theirs.clone())?;
//! assert_eq!(ours.to_geo_types(), theirs);
//! # Ok::<(), geom_core::Error>(())
//! ```

use alloc::vec::Vec;

use geo_types::{Coord, CoordNum};
use geom_core::num::{Orientation, Scalar, orient2d};
use geom_core::{
    Aabb, Error, Geometry, GeometryCollection, LineString, LinearRing, MultiLineString, MultiPoint,
    MultiPolygon, Point2, Polygon, Segment, Triangle,
};

use crate::polygon;

/// Conversion to a type of `geo-types`.
pub trait ToGeoTypes {
    /// Equivalent type.
    type Output;

    /// The same shape, as a type of `geo-types`.
    #[must_use]
    fn to_geo_types(&self) -> Self::Output;
}

/// Conversion from a type of `geo-types`.
pub trait FromGeoTypes<S>: Sized {
    /// The same shape.
    ///
    /// # Errors
    ///
    /// [`Error::TooFewPoints`] for a line of one point, or a ring of 1 to 3 points, the
    /// first one repeated; [`Error::RingNotClosed`] if its first point is NaN. `geo-types`
    /// accepts these shapes, which are not valid.
    fn from_geo_types(source: S) -> Result<Self, Error>;
}

fn coord<T: CoordNum>(p: &Point2<T>) -> Coord<T> {
    let [x, y] = *p.as_array();
    Coord { x, y }
}

const fn point<T: CoordNum>(c: Coord<T>) -> Point2<T> {
    Point2::new([c.x, c.y])
}

fn path<T: CoordNum>(points: &[Point2<T>]) -> geo_types::LineString<T> {
    points.iter().map(coord).collect()
}

fn points<T: CoordNum>(line: geo_types::LineString<T>) -> Vec<Point2<T>> {
    line.0.into_iter().map(point).collect()
}

impl<T: CoordNum> ToGeoTypes for Point2<T> {
    type Output = geo_types::Point<T>;

    fn to_geo_types(&self) -> Self::Output {
        coord(self).into()
    }
}

impl<T: CoordNum> FromGeoTypes<geo_types::Point<T>> for Point2<T> {
    fn from_geo_types(source: geo_types::Point<T>) -> Result<Self, Error> {
        Ok(point(source.0))
    }
}

impl<T: CoordNum> ToGeoTypes for Segment<T> {
    type Output = geo_types::Line<T>;

    fn to_geo_types(&self) -> Self::Output {
        geo_types::Line::new(coord(&self.start), coord(&self.end))
    }
}

impl<T: CoordNum> FromGeoTypes<geo_types::Line<T>> for Segment<T> {
    fn from_geo_types(source: geo_types::Line<T>) -> Result<Self, Error> {
        Ok(Self::new(point(source.start), point(source.end)))
    }
}

impl<T: CoordNum + Scalar> ToGeoTypes for Aabb<T> {
    type Output = geo_types::Rect<T>;

    fn to_geo_types(&self) -> Self::Output {
        geo_types::Rect::new(coord(&self.min()), coord(&self.max()))
    }
}

impl<T: CoordNum + Scalar> FromGeoTypes<geo_types::Rect<T>> for Aabb<T> {
    fn from_geo_types(source: geo_types::Rect<T>) -> Result<Self, Error> {
        Ok(Self::from_corners(point(source.min()), point(source.max())))
    }
}

impl<T: CoordNum> ToGeoTypes for Triangle<T> {
    type Output = geo_types::Triangle<T>;

    /// Puts the corners in counterclockwise order, as `geo-types` wants.
    fn to_geo_types(&self) -> Self::Output {
        let [a, b, c] = self.points.each_ref().map(coord);
        // `Triangle::new` calculates with `T`, which overflows for many integers.
        let float = |p: Coord<T>| Some([p.x.to_f64()?, p.y.to_f64()?]);
        let turn = match (float(a), float(b), float(c)) {
            (Some(a), Some(b), Some(c)) => orient2d(a, b, c),
            _ => None,
        };
        if turn == Some(Orientation::Clockwise) {
            geo_types::Triangle::unchecked_winding(c, b, a)
        } else {
            geo_types::Triangle::unchecked_winding(a, b, c)
        }
    }
}

impl<T: CoordNum> FromGeoTypes<geo_types::Triangle<T>> for Triangle<T> {
    fn from_geo_types(source: geo_types::Triangle<T>) -> Result<Self, Error> {
        let [a, b, c] = source.to_array().map(point);
        Ok(Self::new(a, b, c))
    }
}

impl<T: CoordNum> ToGeoTypes for LineString<T> {
    type Output = geo_types::LineString<T>;

    fn to_geo_types(&self) -> Self::Output {
        path(self.points())
    }
}

impl<T: CoordNum> FromGeoTypes<geo_types::LineString<T>> for LineString<T> {
    fn from_geo_types(source: geo_types::LineString<T>) -> Result<Self, Error> {
        Self::new(points(source))
    }
}

impl<T: CoordNum + Scalar> ToGeoTypes for Polygon<T> {
    type Output = geo_types::Polygon<T>;

    fn to_geo_types(&self) -> Self::Output {
        let exterior = self.exterior().map_or(&[][..], LinearRing::points);
        let holes = self.holes().iter().map(|hole| path(hole.points()));
        geo_types::Polygon::new(path(exterior), holes.collect())
    }
}

impl<T: CoordNum + Scalar> FromGeoTypes<geo_types::Polygon<T>> for Polygon<T> {
    /// Empty rings are skipped, except an empty outer ring around holes.
    fn from_geo_types(source: geo_types::Polygon<T>) -> Result<Self, Error> {
        let (exterior, holes) = source.into_inner();
        let rings = core::iter::once(exterior).chain(holes).map(|ring| {
            let points = points(ring);
            if points.is_empty() {
                return Ok(None);
            }
            LinearRing::new(points).map(Some)
        });
        polygon::from_rings(rings.collect::<Result<_, Error>>()?)
    }
}

/// Checks the ring of a converted shape: it is not closed if its first point is NaN.
fn closed<T: Scalar>(polygon: Polygon<T>) -> Result<Polygon<T>, Error> {
    let points = polygon.exterior().map_or(&[][..], LinearRing::points);
    if points.first() == points.last() {
        Ok(polygon)
    } else {
        Err(Error::RingNotClosed)
    }
}

macro_rules! impl_for_collections {
    ($($type:ident)*) => {$(
        impl<T: CoordNum + Scalar> ToGeoTypes for $type<T> {
            type Output = geo_types::$type<T>;

            fn to_geo_types(&self) -> Self::Output {
                let items = self.0.iter().map(ToGeoTypes::to_geo_types);
                geo_types::$type(items.collect())
            }
        }

        impl<T: CoordNum + Scalar> FromGeoTypes<geo_types::$type<T>> for $type<T> {
            fn from_geo_types(source: geo_types::$type<T>) -> Result<Self, Error> {
                let items = source.0.into_iter().map(FromGeoTypes::from_geo_types);
                Ok(Self(items.collect::<Result<_, _>>()?))
            }
        }
    )*};
}
impl_for_collections!(MultiPoint MultiLineString MultiPolygon GeometryCollection);

impl<T: CoordNum + Scalar> ToGeoTypes for Geometry<T> {
    type Output = geo_types::Geometry<T>;

    fn to_geo_types(&self) -> Self::Output {
        match self {
            Self::Point(g) => g.to_geo_types().into(),
            Self::LineString(g) => g.to_geo_types().into(),
            Self::Polygon(g) => g.to_geo_types().into(),
            Self::MultiPoint(g) => g.to_geo_types().into(),
            Self::MultiLineString(g) => g.to_geo_types().into(),
            Self::MultiPolygon(g) => g.to_geo_types().into(),
            Self::GeometryCollection(g) => {
                geo_types::Geometry::GeometryCollection(g.to_geo_types())
            }
            // `Geometry` is non-exhaustive: a variant added there must be added here.
            _ => unreachable!("every geometry has an equivalent"),
        }
    }
}

impl<T: CoordNum + Scalar> FromGeoTypes<geo_types::Geometry<T>> for Geometry<T> {
    /// A `Line` becomes a `LineString`, a `Rect` and a `Triangle` become a `Polygon`.
    fn from_geo_types(source: geo_types::Geometry<T>) -> Result<Self, Error> {
        use geo_types::Geometry as G;
        Ok(match source {
            G::Point(g) => Point2::from_geo_types(g)?.into(),
            G::Line(g) => LineString::new([g.start, g.end].map(point).to_vec())?.into(),
            G::LineString(g) => LineString::from_geo_types(g)?.into(),
            G::Polygon(g) => Polygon::from_geo_types(g)?.into(),
            G::MultiPoint(g) => MultiPoint::from_geo_types(g)?.into(),
            G::MultiLineString(g) => MultiLineString::from_geo_types(g)?.into(),
            G::MultiPolygon(g) => MultiPolygon::from_geo_types(g)?.into(),
            G::GeometryCollection(g) => GeometryCollection::from_geo_types(g)?.into(),
            G::Rect(g) => closed(Aabb::from_geo_types(g)?.into())?.into(),
            G::Triangle(g) => closed(Triangle::from_geo_types(g)?.into())?.into(),
        })
    }
}
