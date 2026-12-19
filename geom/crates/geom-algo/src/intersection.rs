// SPDX-License-Identifier: MIT OR Apache-2.0
//! Intersection of two segments.

use geom_core::num::{ExactPredicates, Orientation, Predicate, Real};
use geom_core::{Aabb, Point, Point2, Segment};

use crate::exact::{by_position, in_domain, orient};

/// Common part of two segments.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SegmentIntersection<T> {
    /// No common point.
    Disjoint,
    /// The segments share one point, which is an end of at least one of them. It is exact.
    Touching(Point2<T>),
    /// The segments cross between their ends. The point is rounded, but always within the
    /// bounding boxes of both.
    Crossing(Point2<T>),
    /// The segments are on one line and share this part. Its ends are exact.
    Overlapping(Segment<T>),
}

/// Common part of two segments, or `None` if a coordinate is outside the domain of
/// [`orient2d`](geom_core::num::orient2d).
///
/// The kind of intersection is always exact. Only the coordinates of a crossing are rounded.
///
/// ```
/// use geom_algo::{SegmentIntersection, segment_intersection};
/// use geom_core::{Point, Segment};
///
/// let a = Segment::new(Point::new([0.0, 0.0]), Point::new([4.0, 4.0]));
/// let b = Segment::new(Point::new([0.0, 4.0]), Point::new([4.0, 0.0]));
/// let crossing = SegmentIntersection::Crossing(Point::new([2.0, 2.0]));
/// assert_eq!(segment_intersection(&a, &b), Some(crossing));
/// ```
#[must_use]
pub fn segment_intersection<T: Real + ExactPredicates>(
    a: &Segment<T>,
    b: &Segment<T>,
) -> Option<SegmentIntersection<T>> {
    in_domain(&[a.start, a.end, b.start, b.end]).then(|| intersect(a, b))
}

/// [`segment_intersection`] for coordinates already checked.
pub(crate) fn intersect<T: Real + ExactPredicates>(
    s: &Segment<T>,
    t: &Segment<T>,
) -> SegmentIntersection<T> {
    use Orientation::Collinear;
    let (a, b, c, d) = (s.start, s.end, t.start, t.end);
    let common = Aabb::from_corners(a, b).intersection(&Aabb::from_corners(c, d));
    let Some(common) = common else {
        return SegmentIntersection::Disjoint;
    };
    let (c_side, d_side) = (orient(a, b, c), orient(a, b, d));
    if c_side == d_side && c_side != Collinear {
        return SegmentIntersection::Disjoint;
    }
    let (a_side, b_side) = (orient(c, d, a), orient(c, d, b));
    if a_side == b_side && a_side != Collinear {
        return SegmentIntersection::Disjoint;
    }
    if [a_side, b_side, c_side, d_side] == [Collinear; 4] {
        return overlap(s, t);
    }
    // Each segment reaches the line of the other: an end on that line is the common point.
    for (side, end) in [(a_side, a), (b_side, b), (c_side, c), (d_side, d)] {
        if side == Collinear {
            return SegmentIntersection::Touching(end);
        }
    }
    SegmentIntersection::Crossing(crossing(s, t, &common))
}

fn overlap<T: Real>(s: &Segment<T>, t: &Segment<T>) -> SegmentIntersection<T> {
    let sorted = |s: &Segment<T>| {
        if by_position(&s.start, &s.end).is_le() {
            (s.start, s.end)
        } else {
            (s.end, s.start)
        }
    };
    let ((a, b), (c, d)) = (sorted(s), sorted(t));
    let from = if by_position(&a, &c).is_ge() { a } else { c };
    let to = if by_position(&b, &d).is_le() { b } else { d };
    match by_position(&from, &to) {
        core::cmp::Ordering::Less => SegmentIntersection::Overlapping(Segment::new(from, to)),
        core::cmp::Ordering::Equal => SegmentIntersection::Touching(from),
        core::cmp::Ordering::Greater => SegmentIntersection::Disjoint,
    }
}

fn crossing<T: Real + ExactPredicates>(
    s: &Segment<T>,
    t: &Segment<T>,
    common: &Aabb<T>,
) -> Point2<T> {
    // On the shortest segment, where rounding errors are smaller.
    let size = |s: &Segment<T>| s.to_vector().max_norm();
    let (s, t) = if size(s) <= size(t) { (s, t) } else { (t, s) };
    let [a, b, c, d] = [s.start, s.end, t.start, t.end].map(|p| p.to_array());
    let p = T::line_crossing(a, b, c, d);
    Point::new([0, 1].map(|i| {
        let x = p[i].max(common.min()[i]).min(common.max()[i]);
        // Within the box, only numbers close to zero are outside the domain, and the box then
        // contains zero.
        if x.is_in_domain(Predicate::Orient2d) {
            x
        } else {
            T::zero()
        }
    }))
}
