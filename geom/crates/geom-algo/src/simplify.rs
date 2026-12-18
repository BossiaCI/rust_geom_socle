// SPDX-License-Identifier: MIT OR Apache-2.0
//! Simplification of lines and polygons.

use alloc::collections::BinaryHeap;
use alloc::vec::Vec;
use core::cmp::Ordering;

use geom_core::num::{Float, Real};
use geom_core::{
    ClosestPoint, LineString, LinearRing, MultiLineString, MultiPolygon, Point, Polygon, Segment,
};

/// Removes points with little effect on the shape.
///
/// The result is made of points of the original, first and last ones included. Each line and
/// ring is simplified alone: results may cross themselves or each other. Holes reduced to
/// fewer than three corners are removed, and so is a polygon whose outer ring is.
pub trait Simplify<T>: Sized {
    /// Douglas–Peucker: the original points stay within `tolerance` of the result. Best to
    /// keep the general position of lines.
    #[must_use]
    fn simplify(&self, tolerance: T) -> Self;

    /// Visvalingam–Whyatt: removes corners, the smallest first, while the triangle that a
    /// corner makes with its neighbors has an area less than `min_area`. Best to remove
    /// details evenly, for maps at a smaller scale.
    #[must_use]
    fn simplify_by_area(&self, min_area: T) -> Self;
}

/// Positions of the points to keep. A NaN distance keeps the point.
fn douglas_peucker<T: Float, const N: usize>(points: &[Point<T, N>], tolerance: T) -> Vec<bool> {
    if tolerance
        .partial_cmp(&T::zero())
        .is_none_or(Ordering::is_lt)
    {
        return alloc::vec![true; points.len()]; // NaN or negative: removes nothing.
    }
    let mut keep = alloc::vec![false; points.len()];
    let Some(last) = points.len().checked_sub(1) else {
        return keep;
    };
    (keep[0], keep[last]) = (true, true);
    // A list and not a recursion: the depth may reach the number of points.
    let mut parts = alloc::vec![(0, last)];
    while let Some((from, to)) = parts.pop() {
        let line = Segment::new(points[from], points[to]);
        let mut farthest = (from, tolerance);
        for (i, p) in points.iter().enumerate().take(to).skip(from + 1) {
            let distance = line.distance(*p).unwrap_or(T::one() / T::zero());
            if distance > farthest.1 {
                farthest = (i, distance);
            }
        }
        if farthest.0 != from {
            keep[farthest.0] = true;
            parts.extend([(from, farthest.0), (farthest.0, to)]);
        }
    }
    keep
}

/// Corner waiting to be removed, the smallest first in a `BinaryHeap`.
struct Corner<T> {
    area: T,
    position: usize,
    /// Neighbors when the area was computed. If they changed, the entry is outdated.
    neighbors: (usize, usize),
}

impl<T: Real> Ord for Corner<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        // Ties are settled by position, for a result that does not depend on the heap.
        let areas = other
            .area
            .partial_cmp(&self.area)
            .unwrap_or(Ordering::Equal);
        areas.then_with(|| other.position.cmp(&self.position))
    }
}

impl<T: Real> PartialOrd for Corner<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: Real> PartialEq for Corner<T> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl<T: Real> Eq for Corner<T> {}

fn triangle_area<T: Float, const N: usize>([a, b, c]: [Point<T, N>; 3]) -> T {
    // In any dimension: |u|² |v|² − (u · v)² loses digits, hence the height of the triangle.
    let (base, side) = (c - a, b - a);
    let length = base.norm();
    let Some(direction) = base.normalize() else {
        return T::zero();
    };
    let height = (side - direction * direction.dot(side)).norm();
    length * height / (T::one() + T::one())
}

fn visvalingam_whyatt<T: Float, const N: usize>(points: &[Point<T, N>], min_area: T) -> Vec<bool> {
    let mut keep = alloc::vec![true; points.len()];
    let mut links: Vec<(usize, usize)> = (0..points.len())
        .map(|i| (i.saturating_sub(1), i + 1))
        .collect();
    let corner = |position: usize, neighbors: (usize, usize)| {
        let area = triangle_area([points[neighbors.0], points[position], points[neighbors.1]]);
        // NaN and large areas never enter the list.
        (area < min_area).then_some(Corner {
            area,
            position,
            neighbors,
        })
    };
    let last = points.len().saturating_sub(1);
    let mut corners: BinaryHeap<_> = (1..last).filter_map(|i| corner(i, links[i])).collect();
    while let Some(Corner {
        position,
        neighbors,
        ..
    }) = corners.pop()
    {
        if !keep[position] || links[position] != neighbors {
            continue;
        }
        keep[position] = false;
        let (before, after) = neighbors;
        (links[before].1, links[after].0) = (after, before);
        for i in [before, after] {
            if i != 0 && i != last {
                corners.extend(corner(i, links[i]));
            }
        }
    }
    keep
}

fn kept<T: Copy, const N: usize>(points: &[Point<T, N>], keep: &[bool]) -> Vec<Point<T, N>> {
    points
        .iter()
        .zip(keep)
        .filter(|(_, keep)| **keep)
        .map(|(p, _)| *p)
        .collect()
}

fn simplify_line<T: Float, const N: usize>(
    line: &LineString<T, N>,
    method: impl Fn(&[Point<T, N>]) -> Vec<bool>,
) -> LineString<T, N> {
    let points = kept(line.points(), &method(line.points()));
    // The first and last points are kept: never a single point.
    LineString::new(points).unwrap_or_else(|_| line.clone())
}

fn simplify_polygon<T: Float, const N: usize>(
    polygon: &Polygon<T, N>,
    method: impl Fn(&[Point<T, N>]) -> Vec<bool>,
) -> Polygon<T, N> {
    let simplify =
        |ring: &LinearRing<T, N>| LinearRing::new(kept(ring.points(), &method(ring.points()))).ok();
    match polygon.exterior().and_then(simplify) {
        Some(exterior) => Polygon::new(
            exterior,
            polygon.holes().iter().filter_map(simplify).collect(),
        ),
        None => Polygon::empty(),
    }
}

impl<T: Float, const N: usize> Simplify<T> for LineString<T, N> {
    fn simplify(&self, tolerance: T) -> Self {
        simplify_line(self, |points| douglas_peucker(points, tolerance))
    }

    fn simplify_by_area(&self, min_area: T) -> Self {
        simplify_line(self, |points| visvalingam_whyatt(points, min_area))
    }
}

impl<T: Float, const N: usize> Simplify<T> for Polygon<T, N> {
    fn simplify(&self, tolerance: T) -> Self {
        simplify_polygon(self, |points| douglas_peucker(points, tolerance))
    }

    fn simplify_by_area(&self, min_area: T) -> Self {
        simplify_polygon(self, |points| visvalingam_whyatt(points, min_area))
    }
}

impl<T: Float, const N: usize> Simplify<T> for MultiLineString<T, N> {
    fn simplify(&self, tolerance: T) -> Self {
        Self(self.0.iter().map(|g| g.simplify(tolerance)).collect())
    }

    fn simplify_by_area(&self, min_area: T) -> Self {
        Self(
            self.0
                .iter()
                .map(|g| g.simplify_by_area(min_area))
                .collect(),
        )
    }
}

impl<T: Float, const N: usize> Simplify<T> for MultiPolygon<T, N> {
    /// Polygons that disappear are removed from the list.
    fn simplify(&self, tolerance: T) -> Self {
        let polygons = self.0.iter().map(|g| g.simplify(tolerance));
        Self(polygons.filter(|g| g.exterior().is_some()).collect())
    }

    /// Polygons that disappear are removed from the list.
    fn simplify_by_area(&self, min_area: T) -> Self {
        let polygons = self.0.iter().map(|g| g.simplify_by_area(min_area));
        Self(polygons.filter(|g| g.exterior().is_some()).collect())
    }
}
