// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared exact tests. All coordinates must already be in the domain of `orient2d`.

use alloc::vec::Vec;
use core::cmp::Ordering;

use geom_core::num::{ExactPredicates, Orientation, Predicate};
use geom_core::{Point2, Segment};

pub(crate) fn in_domain<'a, T: ExactPredicates>(
    points: impl IntoIterator<Item = &'a Point2<T>>,
) -> bool {
    let is_valid = |x: &T| x.is_in_domain(Predicate::Orient2d);
    points
        .into_iter()
        .all(|p| p.as_array().iter().all(is_valid))
}

pub(crate) fn orient<T: ExactPredicates>(a: Point2<T>, b: Point2<T>, c: Point2<T>) -> Orientation {
    T::orient2d_unchecked(a.to_array(), b.to_array(), c.to_array())
}

pub(crate) fn is_left<T: ExactPredicates>(a: Point2<T>, b: Point2<T>, c: Point2<T>) -> bool {
    orient(a, b, c) == Orientation::CounterClockwise
}

/// Order by x, then y. Along a segment, it is the order of its points.
pub(crate) fn by_position<T: PartialOrd>(a: &Point2<T>, b: &Point2<T>) -> Ordering {
    a.as_array()
        .partial_cmp(b.as_array())
        .unwrap_or(Ordering::Equal)
}

/// Order of two points by direction from a center, counterclockwise from the positive x axis.
pub(crate) fn by_angle<T: ExactPredicates>(
    center: Point2<T>,
    a: Point2<T>,
    b: Point2<T>,
) -> Ordering {
    let is_in_second_half =
        |p: Point2<T>| p.y() < center.y() || (p.y() == center.y() && p.x() < center.x());
    is_in_second_half(a)
        .cmp(&is_in_second_half(b))
        .then_with(|| match orient(center, a, b) {
            Orientation::CounterClockwise => Ordering::Less,
            Orientation::Clockwise => Ordering::Greater,
            Orientation::Collinear => Ordering::Equal,
        })
}

/// Whether the direction from `p` to `q` is strictly to the left of the path `before`, `p`,
/// `after`: inside, for a counterclockwise ring. `q` must not be on the path.
pub(crate) fn is_left_of_corner<T: ExactPredicates>(
    [before, p, after]: [Point2<T>; 3],
    q: Point2<T>,
) -> bool {
    match orient(before, p, after) {
        Orientation::CounterClockwise => is_left(before, p, q) && is_left(p, after, q),
        Orientation::Clockwise => !(is_left(after, p, q) && is_left(p, before, q)),
        Orientation::Collinear => is_left(before, p, q),
    }
}

/// Calls `f` with the positions of the segments whose bounding boxes touch, two by two.
///
/// Sorted by x: fast for usual shapes, quadratic at worst.
pub(crate) fn for_each_close_pair<T: ExactPredicates>(
    segments: &[Segment<T>],
    mut f: impl FnMut(usize, usize),
) {
    let range = |s: &Segment<T>, i: usize| {
        if s.start[i] < s.end[i] {
            (s.start[i], s.end[i])
        } else {
            (s.end[i], s.start[i])
        }
    };
    let mut boxes: Vec<_> = segments
        .iter()
        .enumerate()
        .map(|(i, s)| (range(s, 0), range(s, 1), i))
        .collect();
    boxes.sort_unstable_by(|a, b| a.0.0.partial_cmp(&b.0.0).unwrap_or(Ordering::Equal));
    for (k, &((_, right), (bottom, top), i)) in boxes.iter().enumerate() {
        for &((left, _), (other_bottom, other_top), j) in boxes.iter().skip(k + 1) {
            if left > right {
                break;
            }
            if other_bottom <= top && bottom <= other_top {
                f(i, j);
            }
        }
    }
}
