// SPDX-License-Identifier: MIT OR Apache-2.0
//! Triangulation of polygons by ear clipping.

use alloc::vec::Vec;

use geom_core::num::{ExactPredicates, Orientation, Real};
use geom_core::{IndexedMesh, Point2, Polygon, Segment};

use crate::exact::{
    by_position, for_each_close_pair, in_domain, is_left, is_left_of_corner, orient,
};
use crate::intersection::intersect;
use crate::{Error, SegmentIntersection};

/// Cuts a polygon into triangles, all counterclockwise, without adding points.
///
/// The polygon must be [valid](crate::Validate). Holes may touch the outer ring or each other.
/// Triangles have an area, but may be very thin. Vertices are sorted by position. In O(n²) for
/// usual shapes.
///
/// # Errors
///
/// - [`Error::OutsideDomain`] if a coordinate is NaN or outside the domain of
///   [`orient2d`](geom_core::num::orient2d).
/// - [`Error::InvalidPolygon`] if the algorithm is stuck. An invalid polygon does not always
///   give this error: the triangles may also be wrong.
/// - [`Error::TooManyPoints`] beyond `u32::MAX` points.
///
/// ```
/// use geom_algo::triangulate;
/// use geom_core::{Aabb, Area, Point, Polygon};
///
/// let square = Aabb::from_corners(Point::new([0.0, 0.0]), Point::new([2.0, 2.0]));
/// let mesh = triangulate(&Polygon::from(square))?;
/// assert_eq!(mesh.triangles().len(), 2);
/// assert_eq!(mesh.area(), 4.0);
/// # Ok::<(), geom_algo::Error>(())
/// ```
pub fn triangulate<T: Real + ExactPredicates>(
    polygon: &Polygon<T>,
) -> Result<IndexedMesh<T>, Error> {
    if !in_domain(polygon.rings().iter().flat_map(|ring| ring.points())) {
        return Err(Error::OutsideDomain);
    }
    let mut rings = clean_rings(polygon)?;
    split_where_rings_touch(&mut rings);
    let outline = join_holes(rings)?;

    let mut vertices = outline.clone();
    vertices.sort_unstable_by(by_position);
    vertices.dedup();
    let index = |p: &Point2<T>| {
        let position = vertices.binary_search_by(|q| by_position(q, p)).ok();
        position
            .and_then(|i| u32::try_from(i).ok())
            .ok_or(Error::TooManyPoints)
    };
    let outline = outline
        .iter()
        .map(|p| {
            Ok(Vertex {
                point: *p,
                index: index(p)?,
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let triangles = clip_ears(&outline)?;
    IndexedMesh::new(vertices, triangles).map_err(|_| Error::InvalidPolygon)
}

/// Rings without repeated points: the outer one counterclockwise, then the holes, clockwise.
fn clean_rings<T: Real + ExactPredicates>(
    polygon: &Polygon<T>,
) -> Result<Vec<Vec<Point2<T>>>, Error> {
    let mut rings = Vec::with_capacity(polygon.rings().len());
    for (i, ring) in polygon.rings().iter().enumerate() {
        let mut points = ring.points().to_vec();
        points.dedup();
        points.pop();
        match ring.orientation() {
            Some(Orientation::CounterClockwise) if i > 0 => points.reverse(),
            Some(Orientation::Clockwise) if i == 0 => points.reverse(),
            Some(Orientation::Collinear) | None => return Err(Error::InvalidPolygon),
            Some(_) => {}
        }
        rings.push(points);
    }
    Ok(rings)
}

fn next(i: usize, count: usize) -> usize {
    if i + 1 == count { 0 } else { i + 1 }
}

fn previous(i: usize, count: usize) -> usize {
    if i == 0 { count - 1 } else { i - 1 }
}

fn sides<T: Copy>(ring: &[Point2<T>]) -> impl Iterator<Item = Segment<T>> + '_ {
    (0..ring.len()).map(|i| Segment::new(ring[i], ring[next(i, ring.len())]))
}

/// Adds the points where a ring touches a side of another one to this side. Rings then only
/// touch at points they both have.
pub(crate) fn split_where_rings_touch<T: Real + ExactPredicates>(rings: &mut [Vec<Point2<T>>]) {
    if rings.len() < 2 {
        return;
    }
    let (mut segments, mut sources) = (Vec::new(), Vec::new());
    for (r, ring) in rings.iter().enumerate() {
        segments.extend(sides(ring));
        sources.extend((0..ring.len()).map(|i| (r, i)));
    }
    let mut added = Vec::new();
    for_each_close_pair(&segments, |i, j| {
        if sources[i].0 == sources[j].0 {
            return;
        }
        if let SegmentIntersection::Touching(p) = intersect(&segments[i], &segments[j]) {
            for k in [i, j] {
                if p != segments[k].start && p != segments[k].end {
                    added.push((sources[k], p));
                }
            }
        }
    });
    // From the last position to the first, so that the others stay right.
    added.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| by_position(&a.1, &b.1)));
    added.dedup();
    for group in added.chunk_by(|a, b| a.0 == b.0) {
        let (r, i) = group[0].0;
        let ring = &mut rings[r];
        let is_forward = by_position(&ring[i], &ring[next(i, ring.len())]).is_lt();
        let mut points: Vec<_> = group.iter().map(|(_, p)| *p).collect();
        if !is_forward {
            points.reverse();
        }
        ring.splice(i + 1..i + 1, points);
    }
}

/// Links the holes to the outer ring, to get a single outline that passes twice through the
/// links.
fn join_holes<T: Real + ExactPredicates>(
    rings: Vec<Vec<Point2<T>>>,
) -> Result<Vec<Point2<T>>, Error> {
    let mut rings = rings.into_iter();
    let mut outline = rings.next().unwrap_or_default();
    let mut holes: Vec<_> = rings.collect();
    while !holes.is_empty() {
        // First the holes that touch the outline, then the leftmost one. Nothing but the
        // outline is on the left of that one: one of its points is visible.
        let (hole, from, to) = find_shared_point(&outline, &holes)
            .or_else(|| find_bridge(&outline, &holes))
            .ok_or(Error::InvalidPolygon)?;
        let hole = holes.swap_remove(hole);
        let is_shared = outline[to] == hole[from];
        // The outline up to its point, the whole hole, its first point again, and back.
        let mut link: Vec<_> = hole[from..].iter().chain(&hole[..=from]).copied().collect();
        if is_shared {
            link.remove(0);
        } else {
            link.push(outline[to]);
        }
        outline.splice(to + 1..to + 1, link);
    }
    Ok(outline)
}

/// Hole, position in this hole, position in the outline.
type Link = (usize, usize, usize);

fn corner<T: Copy>(ring: &[Point2<T>], i: usize) -> [Point2<T>; 3] {
    [
        ring[previous(i, ring.len())],
        ring[i],
        ring[next(i, ring.len())],
    ]
}

fn find_shared_point<T: Real + ExactPredicates>(
    outline: &[Point2<T>],
    holes: &[Vec<Point2<T>>],
) -> Option<Link> {
    let mut sorted: Vec<usize> = (0..outline.len()).collect();
    sorted.sort_unstable_by(|a, b| by_position(&outline[*a], &outline[*b]));
    for (h, hole) in holes.iter().enumerate() {
        for (from, p) in hole.iter().enumerate() {
            let start = sorted.partition_point(|i| by_position(&outline[*i], p).is_lt());
            let same = sorted[start..].iter().take_while(|i| outline[**i] == *p);
            // The outline may pass several times here: take the corner that has the hole.
            let after = hole[next(from, hole.len())];
            for &to in same {
                if is_left_of_corner(corner(outline, to), after) {
                    return Some((h, from, to));
                }
            }
        }
    }
    None
}

fn find_bridge<T: Real + ExactPredicates>(
    outline: &[Point2<T>],
    holes: &[Vec<Point2<T>>],
) -> Option<Link> {
    let points = |h: usize| holes[h].iter().enumerate().map(move |(i, p)| (h, i, *p));
    let (h, from, start) = (0..holes.len())
        .flat_map(points)
        .min_by(|a, b| by_position(&a.2, &b.2))?;
    // The closest points are the most likely to be visible.
    let mut candidates: Vec<_> = outline
        .iter()
        .enumerate()
        .map(|(i, p)| ((*p - start).norm_squared(), i))
        .collect();
    candidates.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
    let is_visible = |to: usize| {
        let bridge = Segment::new(start, outline[to]);
        is_left_of_corner(corner(outline, to), start)
            && sides(outline)
                .chain(holes.iter().flat_map(|hole| sides(hole)))
                .all(|side| match intersect(&bridge, &side) {
                    SegmentIntersection::Disjoint => true,
                    SegmentIntersection::Touching(p) => p == bridge.start || p == bridge.end,
                    _ => false,
                })
    };
    candidates
        .into_iter()
        .map(|(_, to)| to)
        .find(|to| is_visible(*to))
        .map(|to| (h, from, to))
}

#[derive(Clone, Copy)]
struct Vertex<T> {
    point: Point2<T>,
    index: u32,
}

/// Cuts corners off the outline one by one.
fn clip_ears<T: Real + ExactPredicates>(outline: &[Vertex<T>]) -> Result<Vec<[u32; 3]>, Error> {
    let mut rest = outline.to_vec();
    let mut triangles = Vec::with_capacity(rest.len().saturating_sub(2));
    let (mut i, mut tried) = (0, 0);
    while rest.len() >= 3 {
        if tried == rest.len() {
            // No ear left: remove a point that has no effect on the area.
            i = (0..rest.len())
                .find(|i| is_flat(&rest, *i))
                .ok_or(Error::InvalidPolygon)?;
        } else if is_ear(&rest, i) {
            let count = rest.len();
            let corner = [previous(i, count), i, next(i, count)];
            triangles.push(corner.map(|i| rest[i].index));
        } else {
            (i, tried) = (next(i, rest.len()), tried + 1);
            continue;
        }
        rest.remove(i);
        // Skips a point after each ear, to avoid a fan of thin triangles.
        (i, tried) = (if i + 1 < rest.len() { i + 1 } else { 0 }, 0);
    }
    Ok(triangles)
}

fn points_around<T: Copy>(rest: &[Vertex<T>], i: usize) -> [Point2<T>; 3] {
    [previous(i, rest.len()), i, next(i, rest.len())].map(|i| rest[i].point)
}

fn is_flat<T: Real + ExactPredicates>(rest: &[Vertex<T>], i: usize) -> bool {
    let [a, b, c] = points_around(rest, i);
    orient(a, b, c) == Orientation::Collinear
}

/// Whether the triangle at this corner is inside the outline and contains no other point.
fn is_ear<T: Real + ExactPredicates>(rest: &[Vertex<T>], i: usize) -> bool {
    let [a, b, c] = points_around(rest, i);
    if !is_left(a, b, c) {
        return false;
    }
    let is_right = |a, b, p| orient(a, b, p) == Orientation::Clockwise;
    !rest.iter().any(|v| {
        let p = v.point;
        // The outline may pass several times through a corner.
        p != a && p != b && p != c && !is_right(c, a, p) && !is_right(a, b, p) && !is_right(b, c, p)
    })
}
