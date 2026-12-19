// SPDX-License-Identifier: MIT OR Apache-2.0
//! Voronoi diagram, from the Delaunay triangulation.

use alloc::vec::Vec;
use core::cmp::Ordering;

use geom_core::num::{ExactPredicates, Orientation, Real};
use geom_core::{Aabb, LinearRing, Point2, Polygon, Vector};

use crate::delaunay::Neighbors;
use crate::exact::{by_position, in_domain, orient};
use crate::{Delaunay, Error, SidePoints, convex_hull};

/// For each point, the part of a box that is closer to it than to the others (Voronoi
/// diagram).
///
/// The result is in the order of the points. It is empty for a point whose part is outside
/// the box, and for a point equal to a previous one. Points may be outside the box.
///
/// Which cells are neighbors is decided exactly. Their corners are rounded, but each is
/// computed once, so that neighbors share it. The cells are valid and convex: where rounding
/// makes a corner go inwards, only one of two neighbors loses it.
///
/// # Errors
///
/// - [`Error::OutsideDomain`] if a coordinate is NaN or outside the domain of
///   [`incircle`](geom_core::num::incircle).
/// - [`Error::TooManyPoints`] beyond about 700 million points.
///
/// ```
/// use geom_algo::voronoi_cells;
/// use geom_core::{Aabb, Area, Point};
///
/// let wells = [[1.0, 1.0], [5.0, 1.0]].map(Point::new);
/// let land = Aabb::from_corners(Point::new([0.0, 0.0]), Point::new([8.0, 2.0]));
/// let cells = voronoi_cells(&wells, &land)?;
/// assert_eq!([cells[0].area(), cells[1].area()], [6.0, 10.0]);
/// # Ok::<(), geom_algo::Error>(())
/// ```
pub fn voronoi_cells<T: Real + ExactPredicates>(
    points: &[Point2<T>],
    area: &Aabb<T>,
) -> Result<Vec<Polygon<T>>, Error> {
    if !in_domain(&[area.min(), area.max()]) {
        return Err(Error::OutsideDomain);
    }
    let delaunay = Delaunay::new(points.to_vec())?;
    let (circles, mut neighbors) = delaunay.circles();
    if circles.is_empty() {
        neighbors = in_line(&delaunay);
    }
    let centers: Vec<_> = circles
        .iter()
        .map(|corners| center(corners.map(|v| points[v as usize])))
        .collect();

    // Corners of the cells, with the position of the cell.
    let mut corners: Vec<(u32, Point2<T>)> = Vec::new();
    for edge in &neighbors {
        for_each_end(points, &centers, edge, area, |p| {
            corners.extend(edge.points.map(|v| (v, p)));
        });
    }
    for p in area.corners() {
        let distance = |(_, q): &(u32, &Point2<T>)| q.distance_squared(p);
        let nearest = (0..).zip(points).min_by(|a, b| {
            let order = distance(a).partial_cmp(&distance(b));
            order.unwrap_or(Ordering::Equal)
        });
        corners.extend(nearest.map(|(v, _)| (v, p)));
    }
    corners.sort_unstable_by_key(|(v, _)| *v);

    let mut cells = alloc::vec![Polygon::empty(); points.len()];
    for group in corners.chunk_by(|a, b| a.0 == b.0) {
        let around: Vec<_> = group.iter().map(|(_, p)| *p).collect();
        let hull = convex_hull(&around, SidePoints::Include).ok_or(Error::OutsideDomain)?;
        let is_flat = hull
            .iter()
            .all(|p| orient(hull[0], hull[hull.len() - 1], *p) == Orientation::Collinear);
        if let (false, Ok(ring)) = (is_flat, LinearRing::from_open(hull)) {
            cells[group[0].0 as usize] = Polygon::new(ring, Vec::new());
        }
    }
    Ok(cells)
}

/// Neighbors when all points are on a line.
fn in_line<T: ExactPredicates>(delaunay: &Delaunay<T>) -> Vec<Neighbors> {
    let points = delaunay.points();
    let mut sorted: Vec<u32> = (0..)
        .zip(points)
        .filter(|(v, _)| delaunay.is_first(*v as usize))
        .map(|(v, _)| v)
        .collect();
    sorted.sort_unstable_by(|v, w| by_position(&points[*v as usize], &points[*w as usize]));
    let pairs = sorted.windows(2).map(|pair| Neighbors {
        points: [pair[0], pair[1]],
        circles: [None; 2],
    });
    pairs.collect()
}

/// Quarter turn to the left.
fn turned<T: Real>(v: Vector<T, 2>) -> Vector<T, 2> {
    Vector::new([-v.y(), v.x()])
}

/// Largest coordinate of a vector, without its sign. Dividing by it avoids overflows.
fn size<T: Real>(v: Vector<T, 2>) -> T {
    v.x().abs().max(v.y().abs())
}

/// Center of the circle through three points, counterclockwise.
fn center<T: Real>([a, b, c]: [Point2<T>; 3]) -> Point2<T> {
    let (u, v) = (b - a, c - a);
    let scale = size(u).max(size(v));
    let (u, v) = (u / scale, v / scale);
    let mut twice_area = turned(u).dot(v);
    if twice_area <= T::zero() {
        // Rounding hides that the corners are not quite on a line. The center is very far, and
        // only its direction matters.
        twice_area = T::EPSILON * T::EPSILON;
    }
    let offset = turned(u) * v.dot(v) - turned(v) * u.dot(u);
    a + offset / (twice_area + twice_area) * scale
}

/// Calls `f` with the ends of the side between two cells, limited to a box: where it ends
/// inside the box, and where it crosses its sides.
fn for_each_end<T: Real>(
    points: &[Point2<T>],
    centers: &[Point2<T>],
    edge: &Neighbors,
    area: &Aabb<T>,
    mut f: impl FnMut(Point2<T>),
) {
    let (min, max) = (area.min(), area.max());
    let is_in = |p: &Point2<T>| (0..2).all(|i| min[i] <= p[i] && p[i] <= max[i]);
    let ends = edge.circles.map(|c| c.map(|c| centers[c as usize]));
    let mut inside = 0;
    for p in ends.iter().flatten().filter(|p| is_in(p)) {
        f(*p);
        inside += 1;
    }
    if inside == 2 {
        return;
    }
    let [a, b] = edge.points.map(|v| points[v as usize]);
    let half = T::one() / (T::one() + T::one());
    let middle = a + (b - a) * half;
    let direction = turned(b - a) / size(b - a);
    // Whether a point of the line is after the first end and before the second one.
    let is_between = |p: Point2<T>| {
        let is_after = |end: Point2<T>| (p - end).dot(direction) >= T::zero();
        let is_before = |end: Point2<T>| (p - end).dot(direction) <= T::zero();
        ends[0].is_none_or(is_after) && ends[1].is_none_or(is_before)
    };
    for axis in 0..2 {
        if direction[axis] == T::zero() {
            continue;
        }
        let other = 1 - axis;
        for side in [min[axis], max[axis]] {
            let slope = direction[other] / direction[axis];
            let mut p = [side; 2];
            p[other] = middle[other] + (side - middle[axis]) * slope;
            let p = Point2::new(p);
            if is_in(&p) && is_between(p) {
                f(p);
            }
        }
    }
}
