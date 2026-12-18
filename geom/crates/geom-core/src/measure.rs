// SPDX-License-Identifier: MIT OR Apache-2.0
//! Area, length, perimeter, centroid and bounding box.

use geom_linalg::{Point, Point2, Vector, Vector2};
use geom_num::{Float, Real, Scalar};

use crate::{
    Aabb, Arc, Circle, Ellipse, Geometry, GeometryCollection, LineString, LinearRing,
    MultiLineString, MultiPoint, MultiPolygon, Polygon, Rectangle, Segment, Triangle,
};

// --- Area ---------------------------------------------------------------------------------

/// Coordinates whose areas can be computed.
pub trait AreaCoord: Scalar {
    /// Type of an area. Not `Self` for integers: an area may end in one half, and would
    /// often overflow.
    type Area: Real;

    /// Signed area of a closed path, positive if counterclockwise. The first point is
    /// repeated at the end.
    #[must_use]
    fn ring_area(points: &[Point2<Self>]) -> Self::Area;
}

macro_rules! impl_area_coord {
    ($($type:ident $wide:ident $convert:expr;)*) => {$(
        impl AreaCoord for $type {
            type Area = $type;

            fn ring_area(points: &[Point2<Self>]) -> Self {
                // Coordinates relative to a point of the ring: far from the origin, rounding
                // would otherwise be larger than the area.
                let Some(origin) = points.first() else {
                    return 0.0;
                };
                let local = |p: Point2<Self>| p.map($wide::from) - origin.map($wide::from);
                let twice: $wide = points
                    .windows(2)
                    .map(|w| local(w[0]).perp_dot(local(w[1])))
                    .sum();
                $convert(twice / 2.0)
            }
        }
    )*};
}

#[allow(clippy::cast_possible_truncation)] // Rounds to the nearest value.
const fn narrow(x: f64) -> f32 {
    x as f32
}
impl_area_coord!(f32 f64 narrow; f64 f64 core::convert::identity;);

macro_rules! impl_area_coord_for_integers {
    ($($type:ident)*) => {$(
        /// Exact, then rounded once to `f64`. Coordinates must be less than 2⁶² in magnitude.
        impl AreaCoord for $type {
            type Area = f64;

            fn ring_area(points: &[Point2<Self>]) -> f64 {
                // Partial sums may wrap around. The total is right if it fits.
                let cross = |a: Point2<Self>, b: Point2<Self>| {
                    let [[ax, ay], [bx, by]] = [a, b].map(|p| p.to_array().map(i128::from));
                    (ax * by).wrapping_sub(ay * bx)
                };
                let twice = points
                    .windows(2)
                    .fold(0_i128, |sum, w| sum.wrapping_add(cross(w[0], w[1])));
                #[allow(clippy::cast_precision_loss)]
                let twice = twice as f64;
                twice / 2.0
            }
        }
    )*};
}
impl_area_coord_for_integers!(i32 i64);

/// Zero of an associated type, for which `T::Area::zero()` is not found.
fn zero<T: Scalar>() -> T {
    T::zero()
}

/// Area, positive or zero whatever the direction of the rings.
pub trait Area {
    /// Type of the result.
    type Output;

    /// Area. Zero for points and lines.
    ///
    /// The area of holes is subtracted. In collections, areas are added, overlaps included.
    #[must_use]
    fn area(&self) -> Self::Output;
}

/// Area with the sign of the direction of the points.
pub trait SignedArea {
    /// Type of the result.
    type Output;

    /// Area, positive if the points are counterclockwise, negative if clockwise.
    ///
    /// Rounded: for the direction alone, use [`LinearRing::orientation`].
    #[must_use]
    fn signed_area(&self) -> Self::Output;
}

impl<T: AreaCoord> SignedArea for LinearRing<T> {
    type Output = T::Area;

    fn signed_area(&self) -> T::Area {
        T::ring_area(self.points())
    }
}

impl<T: AreaCoord> SignedArea for Triangle<T> {
    type Output = T::Area;

    fn signed_area(&self) -> T::Area {
        let [a, b, c] = self.points;
        T::ring_area(&[a, b, c, a])
    }
}

impl<T: AreaCoord> Area for LinearRing<T> {
    type Output = T::Area;

    fn area(&self) -> T::Area {
        self.signed_area().abs()
    }
}

impl<T: AreaCoord> Area for Triangle<T> {
    type Output = T::Area;

    fn area(&self) -> T::Area {
        self.signed_area().abs()
    }
}

impl<T: AreaCoord> Area for Aabb<T> {
    type Output = T::Area;

    fn area(&self) -> T::Area {
        let [a, b, c, d] = self.corners();
        T::ring_area(&[a, b, c, d, a])
    }
}

impl<T: Real> Area for Rectangle<T> {
    type Output = T;

    fn area(&self) -> T {
        self.size().x() * self.size().y()
    }
}

impl<T: Float> Area for Circle<T> {
    type Output = T;

    fn area(&self) -> T {
        T::PI * self.radius() * self.radius()
    }
}

impl<T: Float> Area for Ellipse<T> {
    type Output = T;

    fn area(&self) -> T {
        T::PI * self.semi_axes().x() * self.semi_axes().y()
    }
}

impl<T: AreaCoord> Area for Polygon<T> {
    type Output = T::Area;

    fn area(&self) -> T::Area {
        let exterior = self.exterior().map_or(zero(), Area::area);
        self.holes()
            .iter()
            .fold(exterior, |area, hole| area - hole.area())
    }
}

/// Sum of a measure over the elements of a collection.
macro_rules! sum {
    ($items:expr, $measure:path, $zero:expr) => {
        $items.iter().fold($zero, |sum, g| sum + $measure(g))
    };
}

impl<T: AreaCoord> Area for MultiPolygon<T> {
    type Output = T::Area;

    fn area(&self) -> T::Area {
        sum!(self.0, Area::area, zero())
    }
}

impl<T: AreaCoord> Area for GeometryCollection<T> {
    type Output = T::Area;

    fn area(&self) -> T::Area {
        sum!(self.0, Area::area, zero())
    }
}

impl<T: AreaCoord> Area for Geometry<T> {
    type Output = T::Area;

    fn area(&self) -> T::Area {
        match self {
            Self::Polygon(g) => g.area(),
            Self::MultiPolygon(g) => g.area(),
            Self::GeometryCollection(g) => g.area(),
            Self::Point(_)
            | Self::LineString(_)
            | Self::MultiPoint(_)
            | Self::MultiLineString(_) => zero(),
        }
    }
}

// --- Length and perimeter -----------------------------------------------------------------

/// Length of curves.
pub trait Length {
    /// Type of the result.
    type Output;

    /// Length. Zero for points and for surfaces, which have a [`Perimeter`].
    #[must_use]
    fn length(&self) -> Self::Output;
}

/// Length of the outline of surfaces.
pub trait Perimeter {
    /// Type of the result.
    type Output;

    /// Length of the outline, holes included. Zero for points and lines.
    #[must_use]
    fn perimeter(&self) -> Self::Output;
}

fn path_length<T: Float, const N: usize>(points: &[Point<T, N>]) -> T {
    points
        .windows(2)
        .fold(T::zero(), |sum, w| sum + w[0].distance(w[1]))
}

impl<T: Float, const N: usize> Length for Segment<T, N> {
    type Output = T;

    fn length(&self) -> T {
        self.start.distance(self.end)
    }
}

impl<T: Float, const N: usize> Length for LineString<T, N> {
    type Output = T;

    fn length(&self) -> T {
        path_length(self.points())
    }
}

impl<T: Float, const N: usize> Length for LinearRing<T, N> {
    type Output = T;

    fn length(&self) -> T {
        path_length(self.points())
    }
}

impl<T: Float> Length for Arc<T> {
    type Output = T;

    fn length(&self) -> T {
        self.radius() * self.sweep().abs()
    }
}

impl<T: Float, const N: usize> Length for MultiLineString<T, N> {
    type Output = T;

    fn length(&self) -> T {
        sum!(self.0, Length::length, T::zero())
    }
}

impl<T: Float, const N: usize> Perimeter for Triangle<T, N> {
    type Output = T;

    fn perimeter(&self) -> T {
        let [a, b, c] = self.points;
        path_length(&[a, b, c, a])
    }
}

impl<T: Real> Perimeter for Aabb<T> {
    type Output = T;

    fn perimeter(&self) -> T {
        let half = self.size().x() + self.size().y();
        half + half
    }
}

impl<T: Real> Perimeter for Rectangle<T> {
    type Output = T;

    fn perimeter(&self) -> T {
        let half = self.size().x() + self.size().y();
        half + half
    }
}

impl<T: Float> Perimeter for Circle<T> {
    type Output = T;

    fn perimeter(&self) -> T {
        (T::PI + T::PI) * self.radius()
    }
}

impl<T: Float> Perimeter for Ellipse<T> {
    type Output = T;

    /// Arithmetic–geometric mean (Gauss). The number of correct digits doubles at each step.
    fn perimeter(&self) -> T {
        let [a, b] = self.semi_axes().to_array();
        let (scale, b) = (a.max(b), a.min(b));
        if b <= T::zero() {
            return T::from_f64(4.0) * scale; // Flat: there and back. Zero if both are.
        }
        let half = T::from_f64(0.5);
        let (mut a, mut b) = (T::one(), b / scale);
        let mut sum = (T::one() + b * b) * half;
        let mut weight = T::one();
        for _ in 0..16 {
            let c = (a - b) * half;
            if c <= T::EPSILON * a {
                break;
            }
            sum = sum - weight * c * c;
            weight = weight + weight;
            (a, b) = ((a + b) * half, (a * b).sqrt());
        }
        (T::PI + T::PI) * scale * sum / ((a + b) * half)
    }
}

impl<T: Float, const N: usize> Perimeter for Polygon<T, N> {
    type Output = T;

    fn perimeter(&self) -> T {
        sum!(self.rings(), Length::length, T::zero())
    }
}

impl<T: Float, const N: usize> Perimeter for MultiPolygon<T, N> {
    type Output = T;

    fn perimeter(&self) -> T {
        sum!(self.0, Perimeter::perimeter, T::zero())
    }
}

impl<T: Float> Length for GeometryCollection<T> {
    type Output = T;

    fn length(&self) -> T {
        sum!(self.0, Length::length, T::zero())
    }
}

impl<T: Float> Perimeter for GeometryCollection<T> {
    type Output = T;

    fn perimeter(&self) -> T {
        sum!(self.0, Perimeter::perimeter, T::zero())
    }
}

impl<T: Float> Length for Geometry<T> {
    type Output = T;

    fn length(&self) -> T {
        match self {
            Self::LineString(g) => g.length(),
            Self::MultiLineString(g) => g.length(),
            Self::GeometryCollection(g) => g.length(),
            Self::Point(_) | Self::Polygon(_) | Self::MultiPoint(_) | Self::MultiPolygon(_) => {
                T::zero()
            }
        }
    }
}

impl<T: Float> Perimeter for Geometry<T> {
    type Output = T;

    fn perimeter(&self) -> T {
        match self {
            Self::Polygon(g) => g.perimeter(),
            Self::MultiPolygon(g) => g.perimeter(),
            Self::GeometryCollection(g) => g.perimeter(),
            Self::Point(_)
            | Self::LineString(_)
            | Self::MultiPoint(_)
            | Self::MultiLineString(_) => T::zero(),
        }
    }
}

// --- Bounding box -------------------------------------------------------------------------

/// Smallest axis-aligned box around a shape.
pub trait BoundingBox<T, const N: usize> {
    /// Smallest box, or `None` if there are no points. Coordinates must not be NaN.
    #[must_use]
    fn bounding_box(&self) -> Option<Aabb<T, N>>;
}

macro_rules! impl_bounding_box {
    ($($type:ident $self:ident => $points:expr;)*) => {$(
        impl<T: Scalar, const N: usize> BoundingBox<T, N> for $type<T, N> {
            fn bounding_box(&$self) -> Option<Aabb<T, N>> {
                Aabb::from_points($points)
            }
        }
    )*};
}
impl_bounding_box! {
    Point self => [*self];
    Aabb self => [self.min(), self.max()];
    Segment self => [self.start, self.end];
    Triangle self => self.points;
    LineString self => self.points().iter().copied();
    LinearRing self => self.points().iter().copied();
    MultiPoint self => self.0.iter().copied();
    // Holes are inside the outer ring.
    Polygon self => self.exterior().into_iter().flat_map(LinearRing::points).copied();
}

fn union_of<'a, T: Scalar, const N: usize, G: BoundingBox<T, N> + 'a>(
    items: &'a [G],
) -> Option<Aabb<T, N>> {
    items
        .iter()
        .filter_map(BoundingBox::bounding_box)
        .reduce(|a, b| a.union(&b))
}

impl<T: Scalar, const N: usize> BoundingBox<T, N> for MultiLineString<T, N> {
    fn bounding_box(&self) -> Option<Aabb<T, N>> {
        union_of(&self.0)
    }
}

impl<T: Scalar, const N: usize> BoundingBox<T, N> for MultiPolygon<T, N> {
    fn bounding_box(&self) -> Option<Aabb<T, N>> {
        union_of(&self.0)
    }
}

impl<T: Scalar> BoundingBox<T, 2> for GeometryCollection<T> {
    fn bounding_box(&self) -> Option<Aabb<T>> {
        union_of(&self.0)
    }
}

impl<T: Scalar> BoundingBox<T, 2> for Geometry<T> {
    fn bounding_box(&self) -> Option<Aabb<T>> {
        match self {
            Self::Point(g) => g.bounding_box(),
            Self::LineString(g) => g.bounding_box(),
            Self::Polygon(g) => g.bounding_box(),
            Self::MultiPoint(g) => g.bounding_box(),
            Self::MultiLineString(g) => g.bounding_box(),
            Self::MultiPolygon(g) => g.bounding_box(),
            Self::GeometryCollection(g) => g.bounding_box(),
        }
    }
}

impl<T: Real> BoundingBox<T, 2> for Rectangle<T> {
    fn bounding_box(&self) -> Option<Aabb<T>> {
        Aabb::from_points(self.corners())
    }
}

impl<T: Real> BoundingBox<T, 2> for Circle<T> {
    fn bounding_box(&self) -> Option<Aabb<T>> {
        let half = Vector2::new([self.radius(); 2]);
        Some(Aabb::from_corners(
            self.center() - half,
            self.center() + half,
        ))
    }
}

impl<T: Float> BoundingBox<T, 2> for Ellipse<T> {
    fn bounding_box(&self) -> Option<Aabb<T>> {
        let [cos, sin] = self.axis().into_vector().to_array();
        let [a, b] = self.semi_axes().to_array();
        let half = Vector2::new([(a * cos).hypot(b * sin), (a * sin).hypot(b * cos)]);
        Some(Aabb::from_corners(
            self.center() - half,
            self.center() + half,
        ))
    }
}

impl<T: Float> BoundingBox<T, 2> for Arc<T> {
    fn bounding_box(&self) -> Option<Aabb<T>> {
        let (zero, one) = (T::zero(), T::one());
        let quarter = T::PI * T::from_f64(0.5);
        // The ends, and the extreme points of the circle that are on the arc.
        let extremes = [
            (zero, [one, zero]),
            (quarter, [zero, one]),
            (T::PI, [-one, zero]),
            (-quarter, [zero, -one]),
        ];
        let extremes = extremes
            .into_iter()
            .filter(|(angle, _)| self.covers_angle(*angle))
            .map(|(_, direction)| self.center() + Vector2::new(direction) * self.radius());
        Aabb::from_points([self.at(zero), self.at(one)].into_iter().chain(extremes))
    }
}

// --- Centroid -----------------------------------------------------------------------------

/// Center of mass.
pub trait Centroid<T, const N: usize> {
    /// Center of mass, or `None` if there are no points or if a coordinate is infinite or NaN.
    ///
    /// As in OGC, only the parts of highest dimension count: surfaces if there are any,
    /// otherwise lines, otherwise points. A surface without area counts as its outline, a
    /// line without length as a point.
    #[must_use]
    fn centroid(&self) -> Option<Point<T, N>>;
}

/// Sum of positions, in the frame of [`Centering`], weighted by area, length or number.
#[derive(Clone, Copy)]
struct Moment<T, const N: usize> {
    weight: T,
    sum: Vector<T, N>,
}

impl<T: Float, const N: usize> Moment<T, N> {
    fn zero() -> Self {
        Self {
            weight: T::zero(),
            sum: Vector::zero(),
        }
    }

    fn add(&mut self, weight: T, position: Vector<T, N>) {
        self.weight = self.weight + weight;
        self.sum += position * weight;
    }
}

/// One moment per dimension.
///
/// Positions are relative to the center of the shape and at most 1 in magnitude, to lose no
/// digits far from (0, 0) and not to overflow.
struct Centering<T, const N: usize> {
    origin: Point<T, N>,
    scale: T,
    surfaces: Moment<T, N>,
    lines: Moment<T, N>,
    points: Moment<T, N>,
}

impl<T: Float, const N: usize> Centering<T, N> {
    fn new(around: &Aabb<T, N>) -> Self {
        let (origin, zero) = (around.center(), Moment::zero());
        let half = (around.max() - origin).max_norm();
        let scale = if half > T::zero() { half } else { T::one() };
        Self {
            origin,
            scale,
            surfaces: zero,
            lines: zero,
            points: zero,
        }
    }

    fn local(&self, p: Point<T, N>) -> Point<T, N> {
        Point::origin() + (p - self.origin) / self.scale
    }

    fn point(&mut self, p: Point<T, N>) {
        self.points.add(T::one(), self.local(p).to_vector());
    }

    fn path(&mut self, points: &[Point<T, N>]) {
        for w in points.windows(2) {
            let (a, b) = (self.local(w[0]), self.local(w[1]));
            self.lines.add(a.distance(b), a.midpoint(b).to_vector());
        }
        // Only used if all lengths are zero.
        points.iter().for_each(|p| self.point(*p));
    }

    fn finish(&self) -> Option<Point<T, N>> {
        [self.surfaces, self.lines, self.points]
            .into_iter()
            .find(|m| m.weight > T::zero())
            .map(|m| self.origin + m.sum / m.weight * self.scale)
            .filter(|p| p.is_finite())
    }
}

impl<T: Float> Centering<T, 2> {
    fn polygon(&mut self, polygon: &Polygon<T>) {
        let mut total = Moment::zero();
        let mut noise = T::zero();
        for (i, ring) in polygon.rings().iter().enumerate() {
            let points = ring.points();
            self.path(points);
            let origin = self.local(points[0]);
            // Triangles from the first point of the ring. Their weight is twice their area.
            let (mut moment, mut size, mut count) = (Moment::zero(), T::zero(), T::zero());
            for w in points.windows(2) {
                let (u, v) = (self.local(w[0]) - origin, self.local(w[1]) - origin);
                moment.add(u.perp_dot(v), (u + v) / T::from_f64(3.0));
                size = size + (u.x() * v.y()).abs() + (u.y() * v.x()).abs();
                count = count + T::one();
            }
            noise = noise + size * count * T::EPSILON;
            // Outer rings count as positive and holes as negative, whatever their direction.
            let sign = if (moment.weight < T::zero()) == (i == 0) {
                -T::one()
            } else {
                T::one()
            };
            total.weight = total.weight + moment.weight * sign;
            total.sum += (moment.sum + origin.to_vector() * moment.weight) * sign;
        }
        // Below the noise, the area is zero up to rounding, and the center meaningless.
        if total.weight > noise {
            self.surfaces.weight = self.surfaces.weight + total.weight;
            self.surfaces.sum += total.sum;
        }
    }

    fn geometry(&mut self, geometry: &Geometry<T>) {
        match geometry {
            Geometry::Point(g) => self.point(*g),
            Geometry::LineString(g) => self.path(g.points()),
            Geometry::Polygon(g) => self.polygon(g),
            Geometry::MultiPoint(g) => g.0.iter().for_each(|p| self.point(*p)),
            Geometry::MultiLineString(g) => g.0.iter().for_each(|l| self.path(l.points())),
            Geometry::MultiPolygon(g) => g.0.iter().for_each(|p| self.polygon(p)),
            Geometry::GeometryCollection(g) => g.0.iter().for_each(|g| self.geometry(g)),
        }
    }
}

/// Runs `add` in the frame of the shape.
fn centroid_of<T: Float, const N: usize>(
    shape: &impl BoundingBox<T, N>,
    add: impl FnOnce(&mut Centering<T, N>),
) -> Option<Point<T, N>> {
    let mut centering = Centering::new(&shape.bounding_box()?);
    add(&mut centering);
    centering.finish()
}

impl<T: Float, const N: usize> Centroid<T, N> for LineString<T, N> {
    fn centroid(&self) -> Option<Point<T, N>> {
        centroid_of(self, |c| c.path(self.points()))
    }
}

impl<T: Float, const N: usize> Centroid<T, N> for MultiPoint<T, N> {
    fn centroid(&self) -> Option<Point<T, N>> {
        centroid_of(self, |c| self.0.iter().for_each(|p| c.point(*p)))
    }
}

impl<T: Float, const N: usize> Centroid<T, N> for MultiLineString<T, N> {
    fn centroid(&self) -> Option<Point<T, N>> {
        centroid_of(self, |c| self.0.iter().for_each(|l| c.path(l.points())))
    }
}

impl<T: Float> Centroid<T, 2> for Polygon<T> {
    fn centroid(&self) -> Option<Point2<T>> {
        centroid_of(self, |c| c.polygon(self))
    }
}

impl<T: Float> Centroid<T, 2> for MultiPolygon<T> {
    fn centroid(&self) -> Option<Point2<T>> {
        centroid_of(self, |c| self.0.iter().for_each(|p| c.polygon(p)))
    }
}

impl<T: Float> Centroid<T, 2> for GeometryCollection<T> {
    fn centroid(&self) -> Option<Point2<T>> {
        centroid_of(self, |c| self.0.iter().for_each(|g| c.geometry(g)))
    }
}

impl<T: Float> Centroid<T, 2> for Geometry<T> {
    fn centroid(&self) -> Option<Point2<T>> {
        centroid_of(self, |c| c.geometry(self))
    }
}

impl<T: Real, const N: usize> Centroid<T, N> for Segment<T, N> {
    fn centroid(&self) -> Option<Point<T, N>> {
        Some(self.start.midpoint(self.end))
    }
}

impl<T: Real, const N: usize> Centroid<T, N> for Triangle<T, N> {
    /// Mean of the corners, even if the triangle has no area.
    fn centroid(&self) -> Option<Point<T, N>> {
        let [a, b, c] = self.points;
        let three = T::one() + T::one() + T::one();
        Some(a + ((b - a) + (c - a)) / three)
    }
}

impl<T: Real, const N: usize> Centroid<T, N> for Aabb<T, N> {
    fn centroid(&self) -> Option<Point<T, N>> {
        Some(self.center())
    }
}

impl<T: Float> Centroid<T, 2> for Arc<T> {
    fn centroid(&self) -> Option<Point2<T>> {
        let half = self.sweep() * T::from_f64(0.5);
        let ratio = if half == T::zero() {
            T::one()
        } else {
            half.sin() / half
        };
        Some(self.center() + (self.at(T::from_f64(0.5)) - self.center()) * ratio)
    }
}

macro_rules! impl_centroid_at_center {
    ($($type:ident)*) => {$(
        impl<T: Real> Centroid<T, 2> for $type<T> {
            fn centroid(&self) -> Option<Point2<T>> {
                Some(self.center())
            }
        }
    )*};
}
impl_centroid_at_center!(Rectangle Circle Ellipse);
