// SPDX-License-Identifier: MIT OR Apache-2.0
//! Closest points and distances.

use geom_linalg::{Point, Point2};
use geom_num::{Float, GeomFloat};

use crate::{
    Aabb, Arc, Circle, Contains, Ellipse, Geometry, GeometryCollection, Line, LineString,
    LinearRing, MultiLineString, MultiPoint, MultiPolygon, Polygon, Ray, Rectangle, Segment,
    Triangle,
};

/// Closest point of a shape to a given point, and distance between them.
///
/// Surfaces include their inside: the closest point to a point inside is itself.
pub trait ClosestPoint<T: Float, const N: usize> {
    /// Closest point of the shape. If several are as close, one of them.
    ///
    /// `None` if the shape is empty, or where [`Contains::locate`] returns `None`.
    #[must_use]
    fn closest_point(&self, p: Point<T, N>) -> Option<Point<T, N>>;

    /// Distance to the shape, zero if the point is on it. `None` as for
    /// [`ClosestPoint::closest_point`].
    #[must_use]
    fn distance(&self, p: Point<T, N>) -> Option<T> {
        self.closest_point(p).map(|q| q.distance(p))
    }
}

/// Closest of several points to `p`.
fn closest_of<T: Float, const N: usize>(
    p: Point<T, N>,
    points: impl IntoIterator<Item = Point<T, N>>,
) -> Option<Point<T, N>> {
    let candidates = points.into_iter().map(|q| (q, q.distance(p)));
    candidates
        .reduce(|best, q| if q.1 < best.1 { q } else { best })
        .map(|(q, _)| q)
}

fn closest_on_path<T: Float, const N: usize>(
    points: &[Point<T, N>],
    p: Point<T, N>,
) -> Option<Point<T, N>> {
    closest_of(
        p,
        crate::geometry::segments(points).map(|s| closest_on_segment(&s, p)),
    )
}

fn closest_on_segment<T: Float, const N: usize>(s: &Segment<T, N>, p: Point<T, N>) -> Point<T, N> {
    let direction = s.to_vector();
    let t = direction.dot(p - s.start) / direction.norm_squared();
    if t >= T::one() {
        s.end
    } else if t > T::zero() {
        s.start.lerp(s.end, t)
    } else {
        s.start // Also if the ends are equal: t is NaN.
    }
}

impl<T: Float, const N: usize> ClosestPoint<T, N> for Point<T, N> {
    fn closest_point(&self, _: Self) -> Option<Self> {
        Some(*self)
    }
}

impl<T: Float, const N: usize> ClosestPoint<T, N> for Segment<T, N> {
    fn closest_point(&self, p: Point<T, N>) -> Option<Point<T, N>> {
        Some(closest_on_segment(self, p))
    }
}

impl<T: Float, const N: usize> ClosestPoint<T, N> for Line<T, N> {
    fn closest_point(&self, p: Point<T, N>) -> Option<Point<T, N>> {
        Some(self.at(self.direction.dot(p - self.origin)))
    }
}

impl<T: Float, const N: usize> ClosestPoint<T, N> for Ray<T, N> {
    fn closest_point(&self, p: Point<T, N>) -> Option<Point<T, N>> {
        Some(self.at(self.direction.dot(p - self.origin).max(T::zero())))
    }
}

impl<T: Float, const N: usize> ClosestPoint<T, N> for LineString<T, N> {
    fn closest_point(&self, p: Point<T, N>) -> Option<Point<T, N>> {
        closest_on_path(self.points(), p)
    }
}

/// The ring is a curve here: its inside does not count.
impl<T: Float, const N: usize> ClosestPoint<T, N> for LinearRing<T, N> {
    fn closest_point(&self, p: Point<T, N>) -> Option<Point<T, N>> {
        closest_on_path(self.points(), p)
    }
}

impl<T: Float, const N: usize> ClosestPoint<T, N> for Aabb<T, N> {
    fn closest_point(&self, p: Point<T, N>) -> Option<Point<T, N>> {
        let clamp = |i: usize| p[i].max(self.min()[i]).min(self.max()[i]);
        Some(Point::new(core::array::from_fn(clamp)))
    }
}

impl<T: GeomFloat> ClosestPoint<T, 2> for Triangle<T> {
    fn closest_point(&self, p: Point2<T>) -> Option<Point2<T>> {
        if self.locate(&p)? != crate::Location::Outside {
            return Some(p);
        }
        let [a, b, c] = self.points;
        closest_on_path(&[a, b, c, a], p)
    }
}

impl<T: GeomFloat> ClosestPoint<T, 2> for Polygon<T> {
    fn closest_point(&self, p: Point2<T>) -> Option<Point2<T>> {
        if self.locate(&p)? != crate::Location::Outside {
            return Some(p);
        }
        closest_of(
            p,
            self.rings().iter().filter_map(|ring| ring.closest_point(p)),
        )
    }
}

impl<T: Float> ClosestPoint<T, 2> for Rectangle<T> {
    fn closest_point(&self, p: Point2<T>) -> Option<Point2<T>> {
        let (local, shape) = (self.to_local(p), self.local_box());
        if shape.covers(&local) {
            return Some(p);
        }
        Some(self.to_world(shape.closest_point(local)?))
    }
}

impl<T: Float> ClosestPoint<T, 2> for Circle<T> {
    fn closest_point(&self, p: Point2<T>) -> Option<Point2<T>> {
        let v = p - self.center();
        if v.norm() <= self.radius() {
            return Some(p);
        }
        Some(self.center() + v.normalize()? * self.radius())
    }
}

impl<T: Float> ClosestPoint<T, 2> for Arc<T> {
    fn closest_point(&self, p: Point2<T>) -> Option<Point2<T>> {
        let v = p - self.center();
        let ends = [self.at(T::zero()), self.at(T::one())];
        // At the center, all points of the arc are as close.
        match v.normalize() {
            Some(direction) if self.covers_angle(v.y().atan2(v.x())) => {
                Some(self.center() + direction * self.radius())
            }
            _ => closest_of(p, ends),
        }
    }
}

impl<T: Float> ClosestPoint<T, 2> for Ellipse<T> {
    /// Bisection (D. Eberly, *Distance from a Point to an Ellipse*): slower than Newton's
    /// method, but converges for all points.
    fn closest_point(&self, p: Point2<T>) -> Option<Point2<T>> {
        if self.covers(&p) {
            return Some(p);
        }
        // By symmetry, in the first quadrant.
        let local = self.to_local(p);
        let axes = self.semi_axes();
        if !local.is_finite() {
            return None;
        }
        let y = local.map(geom_num::Real::abs);
        // The closest point is x = a² y / (t + a²), for the t ≥ 0 that puts it on the ellipse.
        let at = |t: T| {
            let coordinate = |i: usize| {
                let square = axes[i] * axes[i];
                if square == T::zero() {
                    T::zero()
                } else {
                    y[i] * (square / (t + square))
                }
            };
            Point2::new([coordinate(0), coordinate(1)])
        };
        let is_outside = |x: Point2<T>| {
            let ratio = |i: usize| {
                if x[i] == T::zero() {
                    T::zero()
                } else {
                    x[i] / axes[i]
                }
            };
            ratio(0).hypot(ratio(1)) > T::one()
        };
        let (mut low, mut high) = (T::zero(), (axes[0] * y[0]).hypot(axes[1] * y[1]));
        if !is_outside(at(low)) {
            high = low; // Only for a flat ellipse, or within rounding of the outline.
        }
        loop {
            let middle = low + (high - low) * T::from_f64(0.5);
            if !(middle > low && middle < high) {
                break; // No representable value is left between them.
            }
            if is_outside(at(middle)) {
                low = middle
            } else {
                high = middle
            }
        }
        let x = at(high);
        let signed = |i: usize| if local[i] < T::zero() { -x[i] } else { x[i] };
        Some(self.to_world(Point2::new([signed(0), signed(1)])))
    }
}

macro_rules! impl_for_collections {
    ($($type:ident)*) => {$(
        impl<T: GeomFloat> ClosestPoint<T, 2> for $type<T> {
            fn closest_point(&self, p: Point2<T>) -> Option<Point2<T>> {
                closest_of(p, self.0.iter().filter_map(|g| g.closest_point(p)))
            }
        }
    )*};
}
impl_for_collections!(MultiPoint MultiLineString MultiPolygon GeometryCollection);

impl<T: GeomFloat> ClosestPoint<T, 2> for Geometry<T> {
    fn closest_point(&self, p: Point2<T>) -> Option<Point2<T>> {
        match self {
            Self::Point(g) => g.closest_point(p),
            Self::LineString(g) => g.closest_point(p),
            Self::Polygon(g) => g.closest_point(p),
            Self::MultiPoint(g) => g.closest_point(p),
            Self::MultiLineString(g) => g.closest_point(p),
            Self::MultiPolygon(g) => g.closest_point(p),
            Self::GeometryCollection(g) => g.closest_point(p),
        }
    }
}
