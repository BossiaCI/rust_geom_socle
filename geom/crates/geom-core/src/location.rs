// SPDX-License-Identifier: MIT OR Apache-2.0
//! Position of points relative to shapes.

use geom_linalg::{Point, Point2};
use geom_num::{ExactPredicates, Float, Orientation, Predicate, Scalar, orient2d};

use crate::{
    Aabb, Circle, Ellipse, Geometry, GeometryCollection, LineString, LinearRing, MultiLineString,
    MultiPoint, MultiPolygon, Polygon, Rectangle, Segment, Triangle,
};

/// Position of a point relative to a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Location {
    /// In the interior: on a line but not at its ends, for a line.
    Inside,
    /// On the outline of a surface, or at an end of a line.
    Boundary,
    /// Not on the shape.
    Outside,
}

/// Position of a point relative to a shape.
///
/// The answer is exact for shapes defined by points: no rounding, no tolerance. For
/// [`Circle`], [`Ellipse`] and [`Rectangle`], it is rounded near the outline.
pub trait Contains<P> {
    /// Position of the point, or `None` if a coordinate is NaN or outside the domain of
    /// [`orient2d`].
    #[must_use]
    fn locate(&self, point: &P) -> Option<Location>;

    /// Whether the point is in the interior. As in OGC, a surface does not contain the points
    /// of its outline: see [`Contains::covers`].
    ///
    /// False where [`Contains::locate`] returns `None`.
    #[must_use]
    fn contains(&self, point: &P) -> bool {
        self.locate(point) == Some(Location::Inside)
    }

    /// Whether the point is on the shape, outline included.
    ///
    /// False where [`Contains::locate`] returns `None`.
    #[must_use]
    fn covers(&self, point: &P) -> bool {
        matches!(
            self.locate(point),
            Some(Location::Inside | Location::Boundary)
        )
    }
}

fn check<T: ExactPredicates>(p: Point2<T>) -> Option<()> {
    p.as_array()
        .iter()
        .all(|x| x.is_in_domain(Predicate::Orient2d))
        .then_some(())
}

fn is_between<T: Scalar>(x: T, a: T, b: T) -> bool {
    (a <= x && x <= b) || (b <= x && x <= a)
}

impl<T: ExactPredicates> Segment<T, 2> {
    fn passes_through(&self, p: Point2<T>) -> Option<bool> {
        let (a, b) = (self.start, self.end);
        let turn = orient2d(a.to_array(), b.to_array(), p.to_array())?;
        Some(
            turn == Orientation::Collinear
                && is_between(p.x(), a.x(), b.x())
                && is_between(p.y(), a.y(), b.y()),
        )
    }
}

/// Winding number: the point is inside if the ring turns around it.
impl<T: ExactPredicates> Contains<Point2<T>> for LinearRing<T> {
    fn locate(&self, p: &Point2<T>) -> Option<Location> {
        locate_in_ring(self.points(), *p)
    }
}

fn locate_in_ring<T: ExactPredicates>(points: &[Point2<T>], p: Point2<T>) -> Option<Location> {
    check(p)?;
    points.iter().try_for_each(|q| check(*q))?;
    let mut turns = 0_i64;
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        // Most segments are entirely above or below the point.
        if !is_between(p.y(), a.y(), b.y()) {
            continue;
        }
        match T::orient2d_unchecked(a.to_array(), b.to_array(), p.to_array()) {
            Orientation::Collinear if is_between(p.x(), a.x(), b.x()) => {
                return Some(Location::Boundary);
            }
            // Counts the crossings of the half-line from p to the right. Each segment has its
            // lower end but not its upper one, to count a shared end only once.
            Orientation::CounterClockwise if a.y() <= p.y() && p.y() < b.y() => turns += 1,
            Orientation::Clockwise if b.y() <= p.y() && p.y() < a.y() => turns -= 1,
            _ => {}
        }
    }
    Some(if turns == 0 {
        Location::Outside
    } else {
        Location::Inside
    })
}

impl<T: ExactPredicates> Contains<Point2<T>> for Triangle<T> {
    fn locate(&self, p: &Point2<T>) -> Option<Location> {
        let [a, b, c] = self.points;
        locate_in_ring(&[a, b, c, a], *p)
    }
}

impl<T: ExactPredicates> Contains<Point2<T>> for Polygon<T> {
    fn locate(&self, p: &Point2<T>) -> Option<Location> {
        check(*p)?;
        let Some(exterior) = self.exterior() else {
            return Some(Location::Outside);
        };
        let location = exterior.locate(p)?;
        if location != Location::Inside {
            return Some(location);
        }
        for hole in self.holes() {
            match hole.locate(p)? {
                Location::Inside => return Some(Location::Outside),
                Location::Boundary => return Some(Location::Boundary),
                Location::Outside => {}
            }
        }
        Some(Location::Inside)
    }
}

impl<T: ExactPredicates> Contains<Point2<T>> for Point2<T> {
    /// A point has an interior, itself, and no boundary.
    fn locate(&self, p: &Point2<T>) -> Option<Location> {
        check(*self)?;
        check(*p)?;
        Some(if self == p {
            Location::Inside
        } else {
            Location::Outside
        })
    }
}

impl<T: ExactPredicates> Contains<Point2<T>> for Segment<T> {
    fn locate(&self, p: &Point2<T>) -> Option<Location> {
        locate_on_lines([[self.start, self.end].as_slice()], *p)
    }
}

impl<T: ExactPredicates> Contains<Point2<T>> for LineString<T> {
    fn locate(&self, p: &Point2<T>) -> Option<Location> {
        locate_on_lines([self.points()], *p)
    }
}

impl<T: ExactPredicates> Contains<Point2<T>> for MultiLineString<T> {
    /// A point is on the boundary if it is an end of an odd number of lines (OGC).
    fn locate(&self, p: &Point2<T>) -> Option<Location> {
        locate_on_lines(self.0.iter().map(LineString::points), *p)
    }
}

/// Counts both ends of a closed line: they cancel out, since it has no boundary.
fn locate_on_lines<'a, T: ExactPredicates>(
    lines: impl IntoIterator<Item = &'a [Point2<T>]>,
    p: Point2<T>,
) -> Option<Location> {
    check(p)?;
    let (mut ends, mut is_on) = (0_usize, false);
    for points in lines {
        ends += [points.first(), points.last()]
            .iter()
            .filter(|q| **q == Some(&p))
            .count();
        for segment in crate::geometry::segments(points) {
            is_on |= segment.passes_through(p)?;
        }
    }
    Some(match (ends % 2, is_on) {
        (1, _) => Location::Boundary,
        (_, true) => Location::Inside,
        (_, false) => Location::Outside,
    })
}

/// Inside if it is inside an element, otherwise on the boundary if it is on one.
fn locate_in_any<'a, P, G: Contains<P> + 'a>(
    items: impl IntoIterator<Item = &'a G>,
    p: &P,
) -> Option<Location> {
    // Looks at all elements, so that the order does not matter if one of them is invalid.
    items
        .into_iter()
        .try_fold(Location::Outside, |result, item| {
            Some(match (result, item.locate(p)?) {
                (Location::Inside, _) | (_, Location::Inside) => Location::Inside,
                (Location::Boundary, _) | (_, Location::Boundary) => Location::Boundary,
                _ => Location::Outside,
            })
        })
}

impl<T: ExactPredicates> Contains<Point2<T>> for MultiPoint<T> {
    fn locate(&self, p: &Point2<T>) -> Option<Location> {
        check(*p)?;
        locate_in_any(&self.0, p)
    }
}

impl<T: ExactPredicates> Contains<Point2<T>> for MultiPolygon<T> {
    fn locate(&self, p: &Point2<T>) -> Option<Location> {
        check(*p)?;
        locate_in_any(&self.0, p)
    }
}

impl<T: ExactPredicates> Contains<Point2<T>> for GeometryCollection<T> {
    /// Inside if it is inside an element, otherwise on the boundary if it is on that of an
    /// element.
    fn locate(&self, p: &Point2<T>) -> Option<Location> {
        check(*p)?;
        locate_in_any(&self.0, p)
    }
}

impl<T: ExactPredicates> Contains<Point2<T>> for Geometry<T> {
    fn locate(&self, p: &Point2<T>) -> Option<Location> {
        match self {
            Self::Point(g) => g.locate(p),
            Self::LineString(g) => g.locate(p),
            Self::Polygon(g) => g.locate(p),
            Self::MultiPoint(g) => g.locate(p),
            Self::MultiLineString(g) => g.locate(p),
            Self::MultiPolygon(g) => g.locate(p),
            Self::GeometryCollection(g) => g.locate(p),
        }
    }
}

/// Exact for all coordinates except NaN.
impl<T: Scalar, const N: usize> Contains<Point<T, N>> for Aabb<T, N> {
    fn locate(&self, p: &Point<T, N>) -> Option<Location> {
        let mut result = Location::Inside;
        for i in 0..N {
            let (from_min, to_max) = (
                p[i].partial_cmp(&self.min()[i])?,
                p[i].partial_cmp(&self.max()[i])?,
            );
            if from_min.is_lt() || to_max.is_gt() {
                result = Location::Outside;
            } else if (from_min.is_eq() || to_max.is_eq()) && result == Location::Inside {
                result = Location::Boundary;
            }
        }
        Some(result)
    }
}

impl<T: Float> Contains<Point2<T>> for Rectangle<T> {
    fn locate(&self, p: &Point2<T>) -> Option<Location> {
        self.local_box().locate(&self.to_local(*p))
    }
}

fn compare_to_one<T: Float>(x: T) -> Option<Location> {
    x.partial_cmp(&T::one()).map(|order| match order {
        core::cmp::Ordering::Less => Location::Inside,
        core::cmp::Ordering::Equal => Location::Boundary,
        core::cmp::Ordering::Greater => Location::Outside,
    })
}

impl<T: Float> Contains<Point2<T>> for Circle<T> {
    fn locate(&self, p: &Point2<T>) -> Option<Location> {
        let distance = self.center().distance(*p);
        if distance == T::zero() && self.radius() == T::zero() {
            return Some(Location::Boundary);
        }
        compare_to_one(distance / self.radius())
    }
}

impl<T: Float> Contains<Point2<T>> for Ellipse<T> {
    fn locate(&self, p: &Point2<T>) -> Option<Location> {
        let local = self.to_local(*p);
        if !local.is_finite() {
            return None;
        }
        let axes = self.semi_axes();
        if axes[0] == T::zero() || axes[1] == T::zero() {
            // A segment: all its points are on the outline.
            let is_on = local[0].abs() <= axes[0] && local[1].abs() <= axes[1];
            return Some(if is_on {
                Location::Boundary
            } else {
                Location::Outside
            });
        }
        compare_to_one((local[0] / axes[0]).hypot(local[1] / axes[1]))
    }
}
