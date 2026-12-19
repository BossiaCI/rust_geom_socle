// SPDX-License-Identifier: MIT OR Apache-2.0
//! Intersections of many segments, and their division into parts that do not cross.

use alloc::vec::Vec;
use core::cmp::Ordering;

use geom_core::num::{ExactPredicates, Orientation, Predicate, Real};
use geom_core::{Aabb, Point2, Segment, Vector};
use geom_index::{RTree, SpatialIndex};

use crate::exact::{by_position, in_domain, orient};
use crate::intersection::intersect;
use crate::{Error, SegmentIntersection};

/// Where the points made by an operation may be.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub enum PrecisionModel<T> {
    /// Any number: each new point is rounded to a close one.
    #[default]
    Floating,
    /// On a grid, the points of the input too: coordinates are multiples of 1 / `scale`, as
    /// in JTS.
    ///
    /// Points closer than the step of the grid may be merged, and no point stays closer than
    /// half a step to a segment that does not end there. Segments thus move by about a step,
    /// or a few of them where many points are close to each other.
    Fixed {
        /// Number of steps per unit: 1000 for millimeters if coordinates are in meters.
        scale: T,
    },
}

/// Part of a segment, made by [`split_at_intersections`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentPart<T> {
    /// The part, in the direction of its source.
    pub segment: Segment<T>,
    /// Position of the source in the input.
    pub source: usize,
}

/// Every pair of segments with a common point, with their positions, the smallest first, and
/// the common part. Pairs are sorted.
///
/// `None` if a coordinate is outside the domain of [`orient2d`](geom_core::num::orient2d). In
/// O((n + k) log n) for usual shapes, where k is the number of pairs whose bounding boxes meet.
///
/// ```
/// use geom_algo::{SegmentIntersection, segment_intersections};
/// use geom_core::{Point, Segment};
///
/// let segment = |a, b| Segment::new(Point::new(a), Point::new(b));
/// let segments = [
///     segment([0.0, 0.0], [4.0, 4.0]),
///     segment([9.0, 0.0], [9.0, 4.0]),
///     segment([0.0, 4.0], [4.0, 0.0]),
/// ];
/// let crossing = SegmentIntersection::Crossing(Point::new([2.0, 2.0]));
/// assert_eq!(segment_intersections(&segments), Some(vec![(0, 2, crossing)]));
/// ```
#[must_use]
pub fn segment_intersections<T: Real + ExactPredicates>(
    segments: &[Segment<T>],
) -> Option<Vec<(usize, usize, SegmentIntersection<T>)>> {
    if !in_domain(segments.iter().flat_map(|s| [&s.start, &s.end])) {
        return None;
    }
    let mut found = Vec::new();
    for_each_intersection(segments, |i, j, common| found.push((i, j, common)));
    found.sort_unstable_by_key(|(i, j, _)| (*i, *j));
    Some(found)
}

fn bounds<T: Real>(s: &Segment<T>) -> Aabb<T> {
    Aabb::from_corners(s.start, s.end)
}

/// Calls `f` with the positions of each pair that meets, and its common part.
pub(crate) fn for_each_intersection<T: Real + ExactPredicates>(
    segments: &[Segment<T>],
    mut f: impl FnMut(usize, usize, SegmentIntersection<T>),
) {
    let boxes = segments.iter().enumerate().map(|(i, s)| (bounds(s), i));
    let tree = RTree::bulk_load(boxes.collect());
    for (i, s) in segments.iter().enumerate() {
        for (_, j) in tree.query_aabb(bounds(s)) {
            if i < *j {
                match intersect(s, &segments[*j]) {
                    SegmentIntersection::Disjoint => {}
                    common => f(i, *j, common),
                }
            }
        }
    }
}

/// Passes before giving up. Most often, the third or fourth one has nothing left to do.
const MAX_PASSES: usize = 8;

/// Divides segments at their intersections: any two parts have no common point, share an
/// end, or have the same two ends.
///
/// The parts of each segment are in order, and the segments too. Segments of zero length, or
/// reduced to a point of the grid, are left out.
///
/// Rounding a new point moves its segments a little, which may make them cross others: this
/// is checked exactly, and divided again if needed. With [`PrecisionModel::Floating`], if this
/// goes on, all points are rounded to a fine grid, with 2⁴⁶ steps at least in `f64` and 2¹⁷ in `f32`
/// between zero and the largest coordinate.
///
/// # Errors
///
/// - [`Error::OutsideDomain`] if a coordinate is NaN or outside the domain of
///   [`orient2d`](geom_core::num::orient2d), or too large for the grid: 2⁴⁹ steps in `f64`,
///   2²⁰ in `f32`.
/// - [`Error::InvalidScale`] if the scale of the grid is not a positive number, or is too
///   large or too small.
/// - [`Error::TooManyPasses`] if rounding always creates new crossings, even on a grid. No
///   example is known.
///
/// ```
/// use geom_algo::{PrecisionModel, split_at_intersections};
/// use geom_core::{Point, Segment};
///
/// let segment = |a, b| Segment::new(Point::new(a), Point::new(b));
/// let cross = [segment([0.0, 0.0], [3.0, 3.0]), segment([0.0, 3.0], [3.0, 0.0])];
/// let parts = split_at_intersections(&cross, PrecisionModel::Floating)?;
/// assert_eq!(parts.len(), 4);
/// assert_eq!(parts[1].segment, segment([1.5, 1.5], [3.0, 3.0]));
///
/// // On the grid of integers.
/// let parts = split_at_intersections(&cross, PrecisionModel::Fixed { scale: 1.0 })?;
/// assert_eq!(parts[1].segment, segment([2.0, 2.0], [3.0, 3.0]));
/// # Ok::<(), geom_algo::Error>(())
/// ```
pub fn split_at_intersections<T: Real + ExactPredicates>(
    segments: &[Segment<T>],
    precision: PrecisionModel<T>,
) -> Result<Vec<SegmentPart<T>>, Error> {
    if !in_domain(segments.iter().flat_map(|s| [&s.start, &s.end])) {
        return Err(Error::OutsideDomain);
    }
    match precision {
        PrecisionModel::Fixed { scale } => split_on_grid(segments, Grid::new(scale)?),
        PrecisionModel::Floating => {
            let whole = |(source, s): (usize, &Segment<T>)| SegmentPart {
                segment: *s,
                source,
            };
            let parts = segments.iter().enumerate().map(whole).collect();
            match split_until_done(parts, find_new_points, |p| p) {
                Err(Error::TooManyPasses) => split_on_grid(segments, Grid::fine(segments)),
                result => result,
            }
        }
    }
}

fn split_on_grid<T: Real + ExactPredicates>(
    segments: &[Segment<T>],
    grid: Grid<T>,
) -> Result<Vec<SegmentPart<T>>, Error> {
    let to_steps = |(source, s): (usize, &Segment<T>)| {
        let segment = Segment::new(grid.to_steps(s.start)?, grid.to_steps(s.end)?);
        Ok(SegmentPart { segment, source })
    };
    let parts = segments.iter().enumerate().map(to_steps);
    let mut parts = split_until_done(parts.collect::<Result<_, _>>()?, find_hot_pixels, round)?;
    for part in &mut parts {
        let s = part.segment;
        part.segment = Segment::new(grid.to_units(s.start), grid.to_units(s.end));
    }
    // A coordinate close to the largest number may be rounded beyond it.
    if !in_domain(
        parts
            .iter()
            .flat_map(|p| [&p.segment.start, &p.segment.end]),
    ) {
        return Err(Error::OutsideDomain);
    }
    Ok(parts)
}

/// Points to add, with the position of their segment.
type Added<T> = Vec<(usize, Point2<T>)>;

/// Divides parts at the points of `find` until there are none. `place` moves the ends where
/// they may be.
fn split_until_done<T: Real + ExactPredicates>(
    mut parts: Vec<SegmentPart<T>>,
    find: impl Fn(&[Segment<T>]) -> Added<T>,
    place: impl Fn(Point2<T>) -> Point2<T>,
) -> Result<Vec<SegmentPart<T>>, Error> {
    let is_placed = |p: &SegmentPart<T>| {
        [p.segment.start, p.segment.end]
            .iter()
            .all(|p| place(*p) == *p)
    };
    parts.retain(|part| part.segment.start != part.segment.end);
    for _ in 0..MAX_PASSES {
        // Parts with the same ends only count once, to always be divided at the same points.
        let sorted = |part: &SegmentPart<T>| {
            let s = part.segment;
            if by_position(&s.start, &s.end).is_lt() {
                s
            } else {
                Segment::new(s.end, s.start)
            }
        };
        let compare = |s: &Segment<T>, t: &Segment<T>| {
            by_position(&s.start, &t.start).then_with(|| by_position(&s.end, &t.end))
        };
        let mut edges: Vec<_> = parts.iter().map(sorted).collect();
        edges.sort_unstable_by(compare);
        edges.dedup();
        let mut added = find(&edges);
        if added.is_empty() && parts.iter().all(is_placed) {
            return Ok(parts);
        }
        added.sort_unstable_by(|(i, p), (j, q)| i.cmp(j).then_with(|| along(&edges[*i], p, q)));
        added.dedup();

        let mut divided = Vec::with_capacity(parts.len() + added.len());
        for part in &parts {
            let edge = sorted(part);
            let edge = edges.binary_search_by(|e| compare(e, &edge));
            let rank = edge.unwrap_or(edges.len()); // Always found.
            let from = added.partition_point(|(i, _)| *i < rank);
            let count = added[from..].iter().take_while(|(i, _)| *i == rank).count();
            let points = added[from..from + count].iter().map(|(_, p)| *p);
            let mut start = place(part.segment.start);
            let mut add = |end| {
                if start != end {
                    let segment = Segment::new(start, end);
                    divided.push(SegmentPart { segment, ..*part });
                }
                start = end;
            };
            if by_position(&part.segment.start, &part.segment.end).is_lt() {
                points.for_each(&mut add);
            } else {
                points.rev().for_each(&mut add);
            }
            add(place(part.segment.end));
        }
        parts = divided;
    }
    Err(Error::TooManyPasses)
}

/// Points where segments meet elsewhere than at their ends. First those that are exact: once
/// divided there, segments that overlap have equal parts.
fn find_new_points<T: Real + ExactPredicates>(segments: &[Segment<T>]) -> Added<T> {
    let (mut exact, mut rounded) = (Vec::new(), Vec::new());
    for_each_intersection(segments, |i, j, common| {
        let mut add = |p: Point2<T>| {
            for k in [i, j] {
                if p != segments[k].start && p != segments[k].end {
                    exact.push((k, p));
                }
            }
        };
        match common {
            SegmentIntersection::Disjoint => {}
            SegmentIntersection::Touching(p) => add(p),
            SegmentIntersection::Overlapping(s) => [s.start, s.end].into_iter().for_each(add),
            SegmentIntersection::Crossing(p) => rounded.extend([(i, p), (j, p)]),
        }
    });
    if exact.is_empty() { rounded } else { exact }
}

/// Order of two points along a segment that passes close to them.
fn along<T: Real>(s: &Segment<T>, p: &Point2<T>, q: &Point2<T>) -> Ordering {
    // Halves: the difference of two huge coordinates overflows.
    let two = T::one() + T::one();
    let size = |axis: usize| (s.end[axis] / two - s.start[axis] / two).abs();
    let main = usize::from(size(1) > size(0));
    let compare = |axis: usize| {
        let order = p[axis].partial_cmp(&q[axis]).unwrap_or(Ordering::Equal);
        if s.start[axis] <= s.end[axis] {
            order
        } else {
            order.reverse()
        }
    };
    compare(main).then_with(|| compare(1 - main))
}

// --- Grid ---------------------------------------------------------------------------------

/// Conversion to steps of the grid: numbers small enough for halves to be exact.
#[derive(Clone, Copy)]
struct Grid<T> {
    scale: T,
}

impl<T: Real + ExactPredicates> Grid<T> {
    fn new(scale: T) -> Result<Self, Error> {
        // So that the points of the grid are in the domain too.
        let is_usable = |x: T| x.is_in_domain(Predicate::Orient2d);
        if scale > T::zero() && is_usable(scale) && is_usable(T::one() / scale) {
            Ok(Self { scale })
        } else {
            Err(Error::InvalidScale)
        }
    }

    /// Grid for points that have no scale of their own.
    fn fine(segments: &[Segment<T>]) -> Self {
        let ends = segments.iter().flat_map(|s| [s.start, s.end]);
        let size = ends.fold(T::zero(), |size, p| size.max(p.to_vector().max_norm()));
        let two = T::one() + T::one();
        let steps = T::one() / (T::EPSILON * two * two * two * two * two);
        // A power of two, to convert without rounding.
        let mut scale = T::one();
        while size * scale > steps {
            scale = scale / two;
        }
        while size * scale * two <= steps && (scale * two).is_in_domain(Predicate::Orient2d) {
            scale = scale * two;
        }
        Self { scale }
    }

    fn to_steps(self, p: Point2<T>) -> Result<Point2<T>, Error> {
        let steps = p.map(|x| x * self.scale).map(|x| {
            // Too small for the predicates. The closest point of the grid is the same.
            if x.abs() < T::one() && !x.is_in_domain(Predicate::Orient2d) {
                T::zero()
            } else {
                x
            }
        });
        // Beyond, the result in units may move by more than 1/16 of a step.
        let eight = (T::one() + T::one()) * (T::one() + T::one()) * (T::one() + T::one());
        if steps.to_vector().max_norm() <= T::one() / (T::EPSILON * eight) {
            Ok(steps)
        } else {
            Err(Error::OutsideDomain)
        }
    }

    fn to_units(self, p: Point2<T>) -> Point2<T> {
        p.map(|x| x / self.scale)
    }
}

/// Center of the cell of a point, for numbers much smaller than 1 / ε: the closest integers,
/// and the largest one for halves, as in [`crosses_pixel`].
fn round<T: Real>(p: Point2<T>) -> Point2<T> {
    // Works without `std`: around this number, the distance between two values is 1.
    let half = T::one() / (T::one() + T::one());
    let large = (T::one() + half) / T::EPSILON;
    p.map(|x| {
        let closest = (x + large) - large;
        if x - closest == half {
            closest + T::one()
        } else {
            closest
        }
    })
}

/// Snap rounding (Hobby, 1999): every cell of the grid that contains an end or a crossing
/// attracts the segments that pass through it. The topology may only collapse, not change.
fn find_hot_pixels<T: Real + ExactPredicates>(segments: &[Segment<T>]) -> Added<T> {
    let mut added = Vec::new();
    let ends: Vec<_> = segments
        .iter()
        .map(|s| [round(s.start), round(s.end)])
        .collect();
    let mut centers = ends.as_flattened().to_vec();
    for_each_intersection(segments, |i, j, common| {
        if let SegmentIntersection::Crossing(p) = common {
            let center = round(p);
            centers.push(center);
            // Even if a rounding error gives the next cell: a crossing must not remain.
            added.extend([(i, center), (j, center)]);
        }
    });
    centers.sort_unstable_by(by_position);
    centers.dedup();
    let pixels = centers.into_iter().map(|p| (Aabb::from_corners(p, p), ()));
    let tree = RTree::bulk_load(pixels.collect());
    let half = T::one() / (T::one() + T::one());
    let margin = Vector::new([half, half]);
    for (i, s) in segments.iter().enumerate() {
        let around = bounds(s);
        let around = Aabb::from_corners(around.min() - margin, around.max() + margin);
        for (pixel, ()) in tree.query_aabb(around) {
            let center = pixel.min();
            if crosses_pixel(s, center) {
                added.push((i, center));
            }
        }
    }
    added.retain(|(i, center)| !ends[*i].contains(center));
    added
}

/// Whether a segment passes through a cell, which contains its left and bottom sides only:
/// each point of the plane is in a single cell. Exact if the center is on the grid.
fn crosses_pixel<T: Real + ExactPredicates>(s: &Segment<T>, center: Point2<T>) -> bool {
    let half = T::one() / (T::one() + T::one());
    let (a, b) = if s.start.x() <= s.end.x() {
        (s.start, s.end)
    } else {
        (s.end, s.start)
    };
    let (left, right) = (center.x() - half, center.x() + half);
    let (bottom, top) = (center.y() - half, center.y() + half);
    let (low, high) = (a.y().min(b.y()), a.y().max(b.y()));
    if a.x() >= right || b.x() < left || low >= top || high < bottom {
        return false;
    }
    if a.x() == b.x() || a.y() == b.y() {
        return true;
    }
    let is_rising = a.y() < b.y();
    // Side of the line for the corners that a line in this direction may only touch, and for
    // the other two.
    let side = |x, y| orient(a, b, Point2::new([x, y]));
    let [first, second] = if is_rising {
        [side(left, top), side(right, bottom)]
    } else {
        [side(left, bottom), side(right, top)]
    };
    let (above, below) = (Orientation::CounterClockwise, Orientation::Clockwise);
    if is_rising {
        // Through one of these corners, only touches the cell, which does not contain them.
        first == above && second == below
    } else {
        // The bottom left corner is in the cell, the top right one is not.
        first != above && second == above
    }
}
