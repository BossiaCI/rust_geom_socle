// SPDX-License-Identifier: MIT OR Apache-2.0
//! Closest points and distances.

use alloc::vec::Vec;

use geom_linalg::{Point, Point2};
use geom_num::{Float, GeomFloat};

use crate::linear::{difference, direction, rescaled};
use crate::{
    Aabb, Arc, BoundingBox, Circle, Contains, Ellipse, Geometry, GeometryCollection, Line,
    LineString, LinearRing, MultiLineString, MultiPoint, MultiPolygon, Polygon, Ray, Rectangle,
    Segment, Triangle,
};

/// Closest point of a shape to a given point, and distance between them.
///
/// Surfaces include their inside: the closest point to a point inside is itself.
pub trait ClosestPoint<T: Float, const N: usize> {
    /// Closest point of the shape. If several are as close, one of them.
    ///
    /// `None` if the shape is empty, if a coordinate is infinite or NaN, if the result
    /// overflows, or where [`Contains::locate`] returns `None`.
    #[must_use]
    fn closest_point(&self, p: Point<T, N>) -> Option<Point<T, N>>;

    /// Distance to the shape, zero if the point is on it. `None` as for
    /// [`ClosestPoint::closest_point`].
    #[must_use]
    fn distance(&self, p: Point<T, N>) -> Option<T> {
        self.closest_point(p).map(|q| q.distance(p))
    }
}

/// `p` if its coordinates are finite.
fn finite<T: Float, const N: usize>(p: Point<T, N>) -> Option<Point<T, N>> {
    p.is_finite().then_some(p)
}

/// Closest of several points to `p`, or `None` if one of them is not finite.
fn closest_of<T: Float, const N: usize>(
    p: Point<T, N>,
    points: impl IntoIterator<Item = Point<T, N>>,
) -> Option<Point<T, N>> {
    finite(p)?;
    let mut best: Option<(Point<T, N>, [T; 2])> = None;
    for q in points {
        let distance = finite(q)?.distance(p);
        // The second number only matters if the first one overflows.
        let distance = [distance, difference(p, q).0.norm()];
        if best.is_none_or(|(_, smallest)| distance < smallest) {
            best = Some((q, distance));
        }
    }
    best.map(|(q, _)| q)
}

fn closest_on_path<T: Float, const N: usize>(
    points: &[Point<T, N>],
    p: Point<T, N>,
) -> Option<Point<T, N>> {
    points.iter().try_for_each(|q| finite(*q).map(|_| ()))?;
    closest_of(
        p,
        crate::geometry::segments(points).map(|s| closest_on_segment(&s, p)),
    )
}

fn closest_on_segment<T: Float, const N: usize>(s: &Segment<T, N>, p: Point<T, N>) -> Point<T, N> {
    let (direction, v) = (s.to_vector(), p - s.start);
    let squared = direction.norm_squared();
    let dot = direction.dot(v);
    let t = if squared.is_finite() && squared * T::EPSILON >= T::MIN_POSITIVE && dot.is_finite() {
        dot / squared
    } else {
        // The square or the product overflows or loses digits.
        let (direction, length_unit) = difference(s.start, s.end);
        let (v, unit) = difference(s.start, p);
        match direction.normalize() {
            Some(axis) => axis.dot(v) / direction.norm() * (unit / length_unit),
            None => T::zero(), // Equal ends.
        }
    };
    if t >= T::one() {
        s.end
    } else if t > T::zero() {
        s.start.lerp(s.end, t)
    } else {
        s.start
    }
}

impl<T: Float, const N: usize> ClosestPoint<T, N> for Point<T, N> {
    fn closest_point(&self, p: Self) -> Option<Self> {
        closest_of(p, [*self])
    }
}

impl<T: Float, const N: usize> ClosestPoint<T, N> for Segment<T, N> {
    fn closest_point(&self, p: Point<T, N>) -> Option<Point<T, N>> {
        closest_on_path(&[self.start, self.end], p)
    }
}

impl<T: Float, const N: usize> ClosestPoint<T, N> for Line<T, N> {
    fn closest_point(&self, p: Point<T, N>) -> Option<Point<T, N>> {
        finite(p)?;
        finite(rescaled([self.origin, p], |[origin, p]| {
            origin + self.direction * self.direction.dot(p - origin)
        }))
    }
}

impl<T: Float, const N: usize> ClosestPoint<T, N> for Ray<T, N> {
    fn closest_point(&self, p: Point<T, N>) -> Option<Point<T, N>> {
        finite(p)?;
        finite(rescaled([self.origin, p], |[origin, p]| {
            let distance = self.direction.dot(p - origin);
            // `max` would turn NaN into 0.
            let is_behind = distance < T::zero();
            origin + self.direction * if is_behind { T::zero() } else { distance }
        }))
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
        finite(p)?;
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
        let (local, shape) = (self.to_local(finite(p)?), self.local_box());
        if shape.covers(&local) {
            return Some(p);
        }
        Some(self.to_world(shape.closest_point(local)?))
    }
}

impl<T: Float> ClosestPoint<T, 2> for Circle<T> {
    fn closest_point(&self, p: Point2<T>) -> Option<Point2<T>> {
        let v = finite(p)? - self.center();
        if v.norm() <= self.radius() {
            return Some(p);
        }
        let direction = direction(self.center(), p)?;
        finite(self.center() + direction * self.radius())
    }
}

impl<T: Float> ClosestPoint<T, 2> for Arc<T> {
    fn closest_point(&self, p: Point2<T>) -> Option<Point2<T>> {
        finite(p)?;
        let ends = [self.at(T::zero()), self.at(T::one())];
        // At the center, all points of the arc are as close.
        match direction(self.center(), p).map(|v| v.into_vector()) {
            Some(v) if self.covers_angle(v.y().atan2(v.x())) => {
                finite(self.center() + v * self.radius())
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
        if !local.is_finite() {
            return None;
        }
        let y = local.to_vector().map(geom_num::Real::abs);
        // In a unit where the squares below do not overflow, nor underflow unless an axis
        // is negligible.
        let scale = self.semi_axes().max_norm();
        if scale <= T::zero() {
            return Some(self.center()); // Reduced to a point.
        }
        // From far away, only the direction of the point matters, up to rounding.
        let far = T::one() / (T::EPSILON * T::EPSILON);
        let distance = y.max_norm();
        let y = if distance / scale <= far {
            y / scale
        } else {
            y / distance * far
        };
        let axes = self.semi_axes() / scale;
        // The closest point is x = a² y / (t + a²), for the t ≥ 0 that puts it on the ellipse.
        let at = |t: T| {
            let coordinate = |i: usize| {
                let square = axes[i] * axes[i];
                if square == T::zero() {
                    T::zero() // Flat, up to rounding.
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
        let x = at(high).map(|x| x * scale);
        let signed = |i: usize| if local[i] < T::zero() { -x[i] } else { x[i] };
        finite(self.to_world(Point2::new([signed(0), signed(1)])))
    }
}

macro_rules! impl_for_collections {
    ($($type:ident)*) => {$(
        impl<T: GeomFloat> ClosestPoint<T, 2> for $type<T> {
            fn closest_point(&self, p: Point2<T>) -> Option<Point2<T>> {
                let mut closest = Vec::new();
                for g in &self.0 {
                    match g.closest_point(p) {
                        Some(q) => closest.push(q),
                        None if g.bounding_box().is_none() => {} // Empty.
                        None => return None,
                    }
                }
                closest_of(p, closest)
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
