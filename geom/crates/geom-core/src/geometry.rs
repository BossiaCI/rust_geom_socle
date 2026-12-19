// SPDX-License-Identifier: MIT OR Apache-2.0
//! Lines, polygons and collections, after the OGC Simple Features model.

use alloc::vec::Vec;

use geom_linalg::{Point, Point2};
use geom_num::{ExactPredicates, Orientation, Scalar, orient2d};

use crate::{Aabb, Error, Rectangle, Segment, Triangle};

/// Path through two points or more, or empty. May cross itself.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LineString<T, const N: usize = 2> {
    points: Vec<Point<T, N>>,
}

/// Other usual name of [`LineString`].
pub type Polyline<T, const N: usize = 2> = LineString<T, N>;

impl<T, const N: usize> LineString<T, N> {
    /// Path through these points.
    ///
    /// # Errors
    ///
    /// [`Error::TooFewPoints`] for a single point.
    pub fn new(points: Vec<Point<T, N>>) -> Result<Self, Error> {
        if points.len() == 1 {
            return Err(Error::TooFewPoints {
                required: 2,
                actual: 1,
            });
        }
        Ok(Self { points })
    }

    /// The points.
    #[must_use]
    pub fn points(&self) -> &[Point<T, N>] {
        &self.points
    }

    /// The points.
    #[must_use]
    pub fn into_points(self) -> Vec<Point<T, N>> {
        self.points
    }
}

impl<T: Scalar, const N: usize> LineString<T, N> {
    /// Whether the last point equals the first one. False if empty.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.points
            .first()
            .is_some_and(|p| self.points.last() == Some(p))
    }

    /// Segments between successive points.
    pub fn segments(&self) -> impl Iterator<Item = Segment<T, N>> + '_ {
        segments(&self.points)
    }
}

pub(crate) fn segments<T: Scalar, const N: usize>(
    points: &[Point<T, N>],
) -> impl Iterator<Item = Segment<T, N>> + '_ {
    points
        .iter()
        .zip(points.iter().skip(1))
        .map(|(a, b)| Segment::new(*a, *b))
}

/// Closed path that bounds a surface: at least 4 points, the last equal to the first.
///
/// Nothing else is checked: a ring may cross itself or have no area.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LinearRing<T, const N: usize = 2> {
    points: Vec<Point<T, N>>,
}

impl<T: Scalar, const N: usize> LinearRing<T, N> {
    /// Ring through these points, the first one repeated at the end.
    ///
    /// # Errors
    ///
    /// [`Error::TooFewPoints`] below 4 points, [`Error::RingNotClosed`] if the last point
    /// is not equal to the first one.
    pub fn new(points: Vec<Point<T, N>>) -> Result<Self, Error> {
        let actual = points.len();
        if actual < 4 {
            return Err(Error::TooFewPoints {
                required: 4,
                actual,
            });
        }
        if points.first() != points.last() {
            return Err(Error::RingNotClosed);
        }
        Ok(Self { points })
    }

    /// Ring through these points, the first one not repeated.
    ///
    /// # Errors
    ///
    /// [`Error::TooFewPoints`] below 3 points, [`Error::RingNotClosed`] if the first point
    /// is NaN.
    pub fn from_open(mut points: Vec<Point<T, N>>) -> Result<Self, Error> {
        let actual = points.len();
        if actual < 3 {
            return Err(Error::TooFewPoints {
                required: 3,
                actual,
            });
        }
        points.extend(points.first().copied());
        Self::new(points)
    }

    /// The points, the first one repeated at the end.
    #[must_use]
    pub fn points(&self) -> &[Point<T, N>] {
        &self.points
    }

    /// Segments between successive points.
    pub fn segments(&self) -> impl Iterator<Item = Segment<T, N>> + '_ {
        segments(&self.points)
    }

    /// Same ring, traversed the other way.
    #[must_use]
    pub fn reversed(mut self) -> Self {
        self.points.reverse();
        self
    }
}

impl<T: ExactPredicates> LinearRing<T, 2> {
    /// Direction of the ring, exact if it does not cross itself.
    ///
    /// [`Orientation::Collinear`] if the ring is flat where it reaches its leftmost point.
    /// `None` if a coordinate is outside the domain of [`orient2d`].
    #[must_use]
    pub fn orientation(&self) -> Option<Orientation> {
        // At the leftmost point (the lowest of them), the ring turns in its own direction.
        let open = self.points.get(1..)?;
        let mut corner = 0;
        for (i, p) in open.iter().enumerate() {
            // Also refuses NaN anywhere in the ring.
            orient2d(p.to_array(), p.to_array(), p.to_array())?;
            if p.as_array() < open[corner].as_array() {
                corner = i;
            }
        }
        let p = open[corner];
        let (before, after) = open.split_at(corner);
        let mut next = after.iter().chain(before).filter(|q| **q != p);
        let mut previous = before
            .iter()
            .rev()
            .chain(after.iter().rev())
            .filter(|q| **q != p);
        let (Some(previous), Some(next)) = (previous.next(), next.next()) else {
            return Some(Orientation::Collinear); // All points are equal.
        };
        orient2d(previous.to_array(), p.to_array(), next.to_array())
    }
}

/// Surface bounded by an outer ring, with holes; or empty.
///
/// Constructors do not check that rings do not cross and that holes are inside.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Polygon<T, const N: usize = 2> {
    /// The outer ring, then the holes.
    rings: Vec<LinearRing<T, N>>,
}

impl<T, const N: usize> Polygon<T, N> {
    /// Polygon with this outer ring and these holes.
    #[must_use]
    pub fn new(exterior: LinearRing<T, N>, holes: Vec<LinearRing<T, N>>) -> Self {
        let mut rings = holes;
        rings.insert(0, exterior);
        Self { rings }
    }

    /// Polygon without any point.
    #[must_use]
    pub const fn empty() -> Self {
        Self { rings: Vec::new() }
    }

    /// Outer ring, or `None` if the polygon is empty.
    #[must_use]
    pub fn exterior(&self) -> Option<&LinearRing<T, N>> {
        self.rings.first()
    }

    /// Holes.
    #[must_use]
    pub fn holes(&self) -> &[LinearRing<T, N>] {
        self.rings.get(1..).unwrap_or_default()
    }

    /// The outer ring, then the holes.
    #[must_use]
    pub fn rings(&self) -> &[LinearRing<T, N>] {
        &self.rings
    }
}

impl<T: ExactPredicates> Polygon<T, 2> {
    /// Same polygon with the OGC orientation: outer ring counterclockwise, holes clockwise.
    ///
    /// Rings whose [orientation](LinearRing::orientation) is not defined do not change.
    #[must_use]
    pub fn oriented(self) -> Self {
        let mut wrong = Orientation::Clockwise;
        let mut rings = self.rings;
        for ring in &mut rings {
            if ring.orientation() == Some(wrong) {
                ring.points.reverse();
            }
            wrong = Orientation::CounterClockwise;
        }
        Self { rings }
    }
}

/// Polygon without holes. The points are known to be enough, and finite or not NaN.
fn polygon_from_corners<T: Scalar, const K: usize>(corners: [Point2<T>; K]) -> Polygon<T> {
    const { assert!(K >= 3) };
    let mut points = corners.to_vec();
    points.push(corners[0]);
    Polygon {
        rings: alloc::vec![LinearRing { points }],
    }
}

impl<T: Scalar> From<Triangle<T, 2>> for Polygon<T> {
    fn from(t: Triangle<T, 2>) -> Self {
        polygon_from_corners(t.points)
    }
}

impl<T: Scalar> From<Aabb<T, 2>> for Polygon<T> {
    fn from(b: Aabb<T, 2>) -> Self {
        polygon_from_corners(b.corners())
    }
}

impl<T: geom_num::Real> From<Rectangle<T>> for Polygon<T> {
    fn from(r: Rectangle<T>) -> Self {
        polygon_from_corners(r.corners())
    }
}

/// Set of points.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MultiPoint<T, const N: usize = 2>(pub Vec<Point<T, N>>);

/// Set of paths.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MultiLineString<T, const N: usize = 2>(pub Vec<LineString<T, N>>);

/// Set of polygons. In a valid one, they touch at isolated points at most.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MultiPolygon<T, const N: usize = 2>(pub Vec<Polygon<T, N>>);

/// Set of geometries of any types.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GeometryCollection<T>(pub Vec<Geometry<T>>);

/// Any 2D geometry of the OGC Simple Features model (ADR-008).
///
/// `==` compares coordinates one by one: two rings with the same shape but another first
/// point are different.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[allow(missing_docs)] // One variant per type.
pub enum Geometry<T> {
    Point(Point2<T>),
    LineString(LineString<T>),
    Polygon(Polygon<T>),
    MultiPoint(MultiPoint<T>),
    MultiLineString(MultiLineString<T>),
    MultiPolygon(MultiPolygon<T>),
    GeometryCollection(GeometryCollection<T>),
}

impl<T: Copy> Geometry<T> {
    /// Visits every point, in the order of the text and binary formats. Rings give their
    /// first point twice, at both ends.
    pub fn for_each_point(&self, visit: &mut impl FnMut(Point2<T>)) {
        let mut all = |points: &[Point2<T>]| points.iter().for_each(|p| visit(*p));
        match self {
            Self::Point(g) => visit(*g),
            Self::LineString(g) => all(g.points()),
            Self::Polygon(g) => g.rings.iter().for_each(|r| all(&r.points)),
            Self::MultiPoint(g) => all(&g.0),
            Self::MultiLineString(g) => g.0.iter().for_each(|g| all(g.points())),
            Self::MultiPolygon(g) => {
                let rings = g.0.iter().flat_map(|g| &g.rings);
                rings.for_each(|r| all(&r.points));
            }
            Self::GeometryCollection(g) => g.0.iter().for_each(|g| g.for_each_point(visit)),
        }
    }

    /// Same geometry with each point replaced, or the first error of the function.
    ///
    /// The result may not be valid, even if this geometry is. Rings stay closed.
    ///
    /// ```
    /// use geom_core::{Geometry, Point, Polygon, Triangle};
    ///
    /// let t = Triangle::new(Point::new([0_i32, 0]), Point::new([1, 0]), Point::new([0, 1]));
    /// let far = Geometry::from(Polygon::from(t)).try_map_points(&mut |p| {
    ///     let x = p.x().checked_add(i32::MAX).ok_or("too far")?;
    ///     Ok(Point::new([x, p.y()]))
    /// });
    /// assert_eq!(far, Err("too far"));
    /// ```
    ///
    /// # Errors
    ///
    /// Those of the function.
    pub fn try_map_points<U: Copy, E>(
        &self,
        replace: &mut impl FnMut(Point2<T>) -> Result<Point2<U>, E>,
    ) -> Result<Geometry<U>, E> {
        if let Self::GeometryCollection(g) = self {
            let parts = g.0.iter().map(|g| g.try_map_points(replace));
            let parts = parts.collect::<Result<_, _>>()?;
            return Ok(GeometryCollection(parts).into());
        }
        let mut all = |points: &[Point2<T>]| -> Result<Vec<_>, E> {
            points.iter().map(|p| replace(*p)).collect()
        };
        Ok(match self {
            Self::Point(g) => Geometry::Point(replace(*g)?),
            Self::LineString(g) => map_line(g, &mut all)?.into(),
            Self::Polygon(g) => map_polygon(g, &mut all)?.into(),
            Self::MultiPoint(g) => MultiPoint(all(&g.0)?).into(),
            Self::MultiLineString(g) => {
                let lines = g.0.iter().map(|g| map_line(g, &mut all));
                MultiLineString(lines.collect::<Result<_, _>>()?).into()
            }
            Self::MultiPolygon(g) => {
                let polygons = g.0.iter().map(|g| map_polygon(g, &mut all));
                MultiPolygon(polygons.collect::<Result<_, _>>()?).into()
            }
            Self::GeometryCollection(_) => unreachable!("above"),
        })
    }
}

fn map_line<T, U, E>(
    line: &LineString<T>,
    all: &mut impl FnMut(&[Point2<T>]) -> Result<Vec<Point2<U>>, E>,
) -> Result<LineString<U>, E> {
    let points = all(&line.points)?;
    Ok(LineString { points })
}

fn map_polygon<T, U: Copy, E>(
    polygon: &Polygon<T>,
    all: &mut impl FnMut(&[Point2<T>]) -> Result<Vec<Point2<U>>, E>,
) -> Result<Polygon<U>, E> {
    let rings = polygon.rings.iter().map(|ring| {
        // The last point is the first one.
        let (_, open) = ring
            .points
            .split_last()
            .unwrap_or_else(|| unreachable!("4 points"));
        let mut points = all(open)?;
        points.push(points[0]);
        Ok(LinearRing { points })
    });
    let rings = rings.collect::<Result<_, _>>()?;
    Ok(Polygon { rings })
}

impl<T> From<Point2<T>> for Geometry<T> {
    fn from(p: Point2<T>) -> Self {
        Self::Point(p)
    }
}

macro_rules! impl_from {
    ($($type:ident)*) => {$(
        impl<T> From<$type<T>> for Geometry<T> {
            fn from(g: $type<T>) -> Self {
                Self::$type(g)
            }
        }
    )*};
}
impl_from!(LineString Polygon MultiPoint MultiLineString MultiPolygon GeometryCollection);
