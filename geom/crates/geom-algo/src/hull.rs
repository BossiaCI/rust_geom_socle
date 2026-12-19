// SPDX-License-Identifier: MIT OR Apache-2.0
//! Convex hull.

use alloc::vec::Vec;

use geom_core::Point2;
use geom_core::num::{ExactPredicates, Orientation};

use crate::exact::{by_position, in_domain, orient};

/// What to do with points on the sides of a hull, between two corners.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SidePoints {
    /// Keep the corners only: the smallest result.
    Skip,
    /// Keep them too.
    Include,
}

/// Convex hull, counterclockwise from the leftmost point. The first point is not repeated.
///
/// Empty if there are no points, and a single point if they are all equal. If they are aligned,
/// the result is the two ends with [`SidePoints::Skip`], and every distinct point in order with
/// [`SidePoints::Include`]. `None` if a coordinate is
/// outside the domain of [`orient2d`](geom_core::num::orient2d). Exact; in O(n log n)
/// (Andrew's monotone chain).
///
/// ```
/// use geom_algo::{SidePoints, convex_hull};
/// use geom_core::Point;
///
/// let points = [[0, 0], [2, 0], [1, 1], [4, 0], [2, 3]].map(Point::new);
/// let corners = [[0, 0], [4, 0], [2, 3]].map(Point::new);
/// assert_eq!(convex_hull(&points, SidePoints::Skip), Some(corners.to_vec()));
/// ```
#[must_use]
pub fn convex_hull<T: ExactPredicates>(
    points: &[Point2<T>],
    side_points: SidePoints,
) -> Option<Vec<Point2<T>>> {
    if !in_domain(points) {
        return None;
    }
    let mut sorted = points.to_vec();
    sorted.sort_unstable_by(by_position);
    sorted.dedup();
    let (Some(&first), Some(&last)) = (sorted.first(), sorted.last()) else {
        return Some(sorted);
    };
    if sorted
        .iter()
        .all(|p| orient(first, last, *p) == Orientation::Collinear)
    {
        if side_points == SidePoints::Skip && sorted.len() > 2 {
            sorted = alloc::vec![first, last];
        }
        return Some(sorted);
    }
    let mut hull = chain(sorted.iter().copied(), side_points);
    let upper = chain(sorted.iter().rev().copied(), side_points);
    // Each chain ends where the other starts.
    hull.pop();
    hull.extend(upper);
    hull.pop();
    Some(hull)
}

/// Lower half of the hull, for points from left to right.
fn chain<T: ExactPredicates>(
    points: impl Iterator<Item = Point2<T>>,
    side_points: SidePoints,
) -> Vec<Point2<T>> {
    let mut chain: Vec<Point2<T>> = Vec::new();
    for p in points {
        while let [.., a, b] = chain[..] {
            match (orient(a, b, p), side_points) {
                (Orientation::CounterClockwise, _)
                | (Orientation::Collinear, SidePoints::Include) => break,
                _ => chain.pop(),
            };
        }
        chain.push(p);
    }
    chain
}
