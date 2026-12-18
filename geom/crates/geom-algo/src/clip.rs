// SPDX-License-Identifier: MIT OR Apache-2.0
//! Parts of geometries inside a box.

use alloc::vec::Vec;

use geom_core::num::{ExactPredicates, Orientation, Real};
use geom_core::{
    Aabb, BoundingBox, Contains, Geometry, GeometryCollection, LineString, LinearRing, Location,
    MultiLineString, MultiPoint, MultiPolygon, Point2, Polygon, Segment, Vector, Vector2,
};

use crate::exact::{by_position, in_domain, orient};
use crate::triangulate::split_where_rings_touch;

/// Part of a geometry inside a box.
pub trait ClipByRect<T> {
    /// Type of the result. A line or a polygon may be cut into several parts.
    type Output;

    /// Part inside the box, or `None` if a coordinate is outside the domain of
    /// [`orient2d`](geom_core::num::orient2d).
    ///
    /// New points are exactly on the sides of the box, and their other coordinate is rounded.
    /// Both polygons on either side of a common line get the same new points. Parts that only
    /// touch the box are left out, except for points.
    #[must_use]
    fn clip_by_rect(&self, rect: &Aabb<T>) -> Option<Self::Output>;
}

fn is_supported<T: ExactPredicates>(rect: &Aabb<T>) -> bool {
    in_domain(&[rect.min(), rect.max()])
}

// --- Lines --------------------------------------------------------------------------------

/// Part of a segment inside a box, with whether each end is an end of the segment
/// (Liang–Barsky).
fn clip_segment<T: Real>(s: &Segment<T>, rect: &Aabb<T>) -> Option<(Segment<T>, [bool; 2])> {
    let mut ends = [(T::zero(), s.start), (T::one(), s.end)];
    let mut is_original = [true; 2];
    for axis in 0..2 {
        let (a, b) = (s.start[axis], s.end[axis]);
        for (limit, is_min) in [(rect.min()[axis], true), (rect.max()[axis], false)] {
            let is_out = |x: T| if is_min { x < limit } else { x > limit };
            match (is_out(a), is_out(b)) {
                (true, true) => return None,
                (false, false) => {}
                (start_is_out, _) => {
                    let t = (limit - a) / (b - a);
                    let (end, is_closer) = if start_is_out {
                        (0, t > ends[0].0)
                    } else {
                        (1, t < ends[1].0)
                    };
                    if is_closer {
                        ends[end] = (t, cross(s, axis, limit));
                        is_original[end] = false;
                    }
                }
            }
        }
    }
    let [(from, start), (to, end)] = ends;
    (from < to && start != end).then_some((Segment::new(start, end), is_original))
}

/// Point where a segment crosses a line parallel to an axis. Does not depend on the direction
/// of the segment.
fn cross<T: Real>(s: &Segment<T>, axis: usize, limit: T) -> Point2<T> {
    let is_forward = by_position(&s.start, &s.end).is_le();
    let (a, b) = if is_forward {
        (s.start, s.end)
    } else {
        (s.end, s.start)
    };
    let mut p = a.lerp(b, (limit - a[axis]) / (b[axis] - a[axis]));
    let other = 1 - axis;
    p[other] = p[other]
        .max(a[other].min(b[other]))
        .min(a[other].max(b[other]));
    p[axis] = limit;
    p
}

impl<T: Real + ExactPredicates> ClipByRect<T> for LineString<T> {
    type Output = MultiLineString<T>;

    fn clip_by_rect(&self, rect: &Aabb<T>) -> Option<MultiLineString<T>> {
        if !(is_supported(rect) && in_domain(self.points())) {
            return None;
        }
        let mut lines = Vec::new();
        let mut current: Vec<Point2<T>> = Vec::new();
        for segment in self.segments().filter(|s| s.start != s.end) {
            let Some((part, [starts, ends])) = clip_segment(&segment, rect) else {
                lines.push(core::mem::take(&mut current));
                continue;
            };
            if !starts || current.is_empty() {
                lines.push(core::mem::replace(&mut current, alloc::vec![part.start]));
            }
            current.push(part.end);
            if !ends {
                lines.push(core::mem::take(&mut current));
            }
        }
        lines.push(current);
        let lines = lines.into_iter().filter(|line| !line.is_empty());
        Some(MultiLineString(
            lines
                .filter_map(|line| LineString::new(line).ok())
                .collect(),
        ))
    }
}

impl<T: Real + ExactPredicates> ClipByRect<T> for MultiLineString<T> {
    type Output = Self;

    fn clip_by_rect(&self, rect: &Aabb<T>) -> Option<Self> {
        let mut lines = Vec::new();
        for line in &self.0 {
            lines.extend(line.clip_by_rect(rect)?.0);
        }
        Some(Self(lines))
    }
}

// --- Polygons -----------------------------------------------------------------------------

/// Closed path, the first point not repeated.
type Path<T> = Vec<Point2<T>>;

/// Polygon as an outer ring, counterclockwise, and holes, clockwise.
struct Piece<T> {
    exterior: Path<T>,
    holes: Vec<Path<T>>,
}

/// Side of the box: keeps the points where the coordinate `axis` is more than `limit`, or less.
#[derive(Clone, Copy)]
struct Side<T> {
    axis: usize,
    limit: T,
    keeps_larger: bool,
}

impl<T: Real> Side<T> {
    fn has_inside(&self, p: &Point2<T>) -> bool {
        // A point on the line is outside: no special case is left.
        if self.keeps_larger {
            p[self.axis] > self.limit
        } else {
            p[self.axis] < self.limit
        }
    }

    /// Position along the line, with the inside on the right.
    fn position(&self, p: &Point2<T>) -> T {
        // The inward normal, a quarter turn counterclockwise.
        let x = if self.keeps_larger {
            T::one()
        } else {
            -T::one()
        };
        let normal = if self.axis == 0 {
            [x, T::zero()]
        } else {
            [T::zero(), x]
        };
        let along: Vector2<T> = Vector::new(normal).perp();
        along.dot(p.to_vector())
    }
}

impl<T: Real + ExactPredicates> ClipByRect<T> for Polygon<T> {
    type Output = MultiPolygon<T>;

    /// The polygon must be [valid](crate::Validate). So is the result, up to rounding.
    fn clip_by_rect(&self, rect: &Aabb<T>) -> Option<MultiPolygon<T>> {
        if !is_supported(rect) || !in_domain(self.rings().iter().flat_map(|r| r.points())) {
            return None;
        }
        let Some(around) = self.bounding_box() else {
            return Some(MultiPolygon(Vec::new()));
        };
        let covers = |p| rect.locate(&p).is_some_and(|l| l != Location::Outside);
        if covers(around.min()) && covers(around.max()) {
            return Some(MultiPolygon(alloc::vec![self.clone()]));
        }
        if !around.intersects(rect) {
            return Some(MultiPolygon(Vec::new()));
        }
        let oriented = self.clone().oriented();
        let path = |ring: &LinearRing<T>| {
            let mut points = ring.points().to_vec();
            points.dedup();
            points.pop();
            points
        };
        let mut paths: Vec<Path<T>> = oriented.rings().iter().map(path).collect();
        split_where_rings_touch(&mut paths);
        let exterior = paths.remove(0); // The box exists, hence the ring.
        let mut pieces = alloc::vec![Piece {
            exterior,
            holes: paths,
        }];
        for axis in 0..2 {
            for (limit, keeps_larger) in [(rect.min()[axis], true), (rect.max()[axis], false)] {
                let side = Side {
                    axis,
                    limit,
                    keeps_larger,
                };
                pieces = pieces
                    .into_iter()
                    .flat_map(|piece| clip_piece(piece, &side))
                    .collect();
            }
        }
        let polygon = |piece: Piece<T>| {
            let ring = |path| LinearRing::from_open(path).ok();
            Some(Polygon::new(
                ring(piece.exterior)?,
                piece.holes.into_iter().filter_map(ring).collect(),
            ))
        };
        Some(MultiPolygon(
            pieces.into_iter().filter_map(polygon).collect(),
        ))
    }
}

/// Part of a path inside, from the point where it enters to the point where it leaves.
struct Chain<T> {
    points: Vec<Point2<T>>,
}

/// Clips by one side, as in Sutherland–Hodgman. Instead of following the side from one part to
/// the next, which would link them by flat bridges, joins the points where the outline enters
/// and leaves in their order along the side.
fn clip_piece<T: Real + ExactPredicates>(piece: Piece<T>, side: &Side<T>) -> Vec<Piece<T>> {
    let mut chains = Vec::new();
    let mut keep_or_cut = |path: Path<T>| {
        let inside = path.iter().filter(|p| side.has_inside(p)).count();
        if inside == path.len() {
            return Some(path);
        }
        if inside > 0 {
            cut(&path, side, &mut chains);
        }
        None
    };
    let exterior = keep_or_cut(piece.exterior);
    let holes: Vec<_> = piece
        .holes
        .into_iter()
        .filter_map(&mut keep_or_cut)
        .collect();
    if let Some(exterior) = exterior {
        return alloc::vec![Piece { exterior, holes }];
    }
    let mut paths = join(chains, side);
    paths.extend(holes.into_iter().filter(|hole| hole.len() >= 3));
    let (mut pieces, mut holes) = (Vec::new(), Vec::new());
    for path in separate(paths) {
        let orientation = LinearRing::from_open(path.clone()).map(|ring| ring.orientation());
        match orientation {
            Ok(Some(Orientation::CounterClockwise)) => pieces.push(Piece {
                exterior: path,
                holes: Vec::new(),
            }),
            Ok(Some(Orientation::Clockwise)) => holes.push(path),
            _ => {} // Flat.
        }
    }
    for hole in holes {
        let around = match pieces.len() {
            1 => Some(0),
            _ => pieces
                .iter()
                .position(|piece| is_around(&piece.exterior, &hole)),
        };
        if let Some(i) = around {
            pieces[i].holes.push(hole);
        }
    }
    pieces
}

/// Paths with the same sides, such that none passes twice through a point, and that each
/// connected part of the surface has a single outer path.
///
/// The surface is on the left of the paths, which do not cross but may touch: once cut, a
/// hole that touched the outer ring becomes a part of it.
fn separate<T: Real + ExactPredicates>(paths: Vec<Path<T>>) -> Vec<Path<T>> {
    let (mut points, mut next) = (Vec::new(), Vec::new());
    for path in &paths {
        let first = points.len();
        points.extend_from_slice(path);
        next.extend(first + 1..=points.len());
        if let Some(last) = next.last_mut() {
            *last = first;
        }
    }
    let mut previous = alloc::vec![0; next.len()];
    for (i, n) in next.iter().enumerate() {
        previous[*n] = i;
    }
    let mut order: Vec<usize> = (0..points.len()).collect();
    order.sort_unstable_by(|a, b| by_position(&points[*a], &points[*b]));
    let groups = order.chunk_by(|a, b| points[*a] == points[*b]);
    // Number of the point, the same for all passages.
    let mut names = alloc::vec![0; points.len()];
    let mut following = next.clone();
    let mut is_simple = true;
    for (name, group) in groups.enumerate() {
        group.iter().for_each(|i| names[*i] = name);
        if group.len() > 1 {
            is_simple = false;
            turn_left_at(&points, &previous, &next, group, &mut following);
        }
    }
    if is_simple {
        return paths;
    }

    let mut loops = Vec::new();
    let mut is_done = alloc::vec![false; points.len()];
    // Place of each point in the current path.
    let mut places: Vec<Option<usize>> = alloc::vec![None; points.len()];
    for first in 0..points.len() {
        let (mut path, mut i) = (Vec::new(), first);
        while !core::mem::replace(&mut is_done[i], true) {
            if let Some(place) = places[names[i]] {
                // Back to the same point: what is between is a path of its own.
                for j in &path[place..] {
                    places[names[*j]] = None;
                }
                loops.push(path.split_off(place));
            }
            places[names[i]] = Some(path.len());
            path.push(i);
            i = following[i];
        }
        path.iter().for_each(|j| places[names[*j]] = None);
        loops.push(path);
    }
    let path = |path: Vec<usize>| path.into_iter().map(|i| points[i]).collect();
    loops.into_iter().map(path).collect()
}

/// Where paths touch, makes each of them continue along the sector of the surface that it
/// follows.
fn turn_left_at<T: Real + ExactPredicates>(
    points: &[Point2<T>],
    previous: &[usize],
    next: &[usize],
    group: &[usize],
    following: &mut [usize],
) {
    let center = points[group[0]];
    // Neighbors of the point, counterclockwise, with whether the path arrives from there.
    let arrivals = group.iter().map(|i| (points[previous[*i]], true, *i));
    let departures = group.iter().map(|i| (points[next[*i]], false, *i));
    let mut spokes: Vec<_> = arrivals.chain(departures).collect();
    let is_below = |p: &Point2<T>| is_in_second_half(&center, p);
    spokes.sort_by(|(a, ..), (b, ..)| {
        is_below(a)
            .cmp(&is_below(b))
            .then_with(|| match orient(center, *a, *b) {
                Orientation::CounterClockwise => core::cmp::Ordering::Less,
                Orientation::Clockwise => core::cmp::Ordering::Greater,
                Orientation::Collinear => core::cmp::Ordering::Equal,
            })
    });
    let pairs = || spokes.iter().zip(spokes.iter().cycle().skip(1));
    // Arrivals and departures alternate, unless paths cross or share a side.
    if pairs().all(|(a, b)| a.1 != b.1) {
        for ((.., departure), (_, is_arrival, arrival)) in pairs() {
            if *is_arrival {
                following[*arrival] = next[*departure];
            }
        }
    }
}

/// Whether the direction from the center to the point is in the second half turn.
fn is_in_second_half<T: Real>(center: &Point2<T>, p: &Point2<T>) -> bool {
    p.y() < center.y() || (p.y() == center.y() && p.x() < center.x())
}

fn is_around<T: Real + ExactPredicates>(exterior: &Path<T>, hole: &Path<T>) -> bool {
    let Ok(ring) = LinearRing::from_open(exterior.clone()) else {
        return false;
    };
    let mut locations = hole.iter().filter_map(|p| ring.locate(p));
    locations.find(|l| *l != Location::Boundary) == Some(Location::Inside)
}

/// Cuts a path that is partly inside into chains.
fn cut<T: Real>(path: &[Point2<T>], side: &Side<T>, chains: &mut Vec<Chain<T>>) {
    // Starts outside, so that no chain is cut in two.
    let start = path.iter().position(|p| !side.has_inside(p)).unwrap_or(0);
    let points = path[start..].iter().chain(&path[..=start]);
    let mut previous: Option<Point2<T>> = None;
    let mut chain = Vec::new();
    for &p in points {
        if let Some(before) = previous {
            let was_inside = side.has_inside(&before);
            if was_inside != side.has_inside(&p) {
                chain.push(cross(&Segment::new(before, p), side.axis, side.limit));
            }
            if side.has_inside(&p) {
                chain.push(p);
            } else if was_inside {
                chains.push(Chain {
                    points: core::mem::take(&mut chain),
                });
            }
        }
        previous = Some(p);
    }
}

/// Joins chains along the side into closed paths.
///
/// With the inside of the polygon on the left of its outline, the points met along the side
/// are in turn an entry and an exit, and the side is inside the polygon between them. The
/// exit at each rank is thus followed by the entry at the same rank.
fn join<T: Real>(chains: Vec<Chain<T>>, side: &Side<T>) -> Vec<Path<T>> {
    let sorted = |end: fn(&Chain<T>) -> Option<&Point2<T>>| {
        let position = |i: &usize| end(&chains[*i]).map(|p| side.position(p));
        let mut order: Vec<usize> = (0..chains.len()).collect();
        order.sort_by(|a, b| {
            position(a)
                .partial_cmp(&position(b))
                .unwrap_or(core::cmp::Ordering::Equal)
        });
        order
    };
    let entries = sorted(|chain| chain.points.first());
    let exits = sorted(|chain| chain.points.last());
    let mut following = alloc::vec![0; chains.len()];
    for (exit, entry) in exits.into_iter().zip(entries) {
        following[exit] = entry;
    }
    let mut chains: Vec<Option<Chain<T>>> = chains.into_iter().map(Some).collect();
    let mut paths = Vec::new();
    for first in 0..chains.len() {
        let (mut path, mut i) = (Vec::new(), first);
        while let Some(chain) = chains[i].take() {
            path.extend(chain.points);
            i = following[i];
        }
        path.dedup();
        if path.first() == path.last() {
            path.pop();
        }
        if path.len() >= 3 {
            paths.push(path);
        }
    }
    paths
}

impl<T: Real + ExactPredicates> ClipByRect<T> for MultiPolygon<T> {
    type Output = Self;

    fn clip_by_rect(&self, rect: &Aabb<T>) -> Option<Self> {
        let mut polygons = Vec::new();
        for polygon in &self.0 {
            polygons.extend(polygon.clip_by_rect(rect)?.0);
        }
        Some(Self(polygons))
    }
}

// --- Other types --------------------------------------------------------------------------

impl<T: Real + ExactPredicates> ClipByRect<T> for MultiPoint<T> {
    type Output = Self;

    /// Keeps the points on the sides of the box too.
    fn clip_by_rect(&self, rect: &Aabb<T>) -> Option<Self> {
        if !(is_supported(rect) && in_domain(&self.0)) {
            return None;
        }
        Some(Self(
            self.0.iter().filter(|p| rect.covers(*p)).copied().collect(),
        ))
    }
}

impl<T: Real + ExactPredicates> ClipByRect<T> for GeometryCollection<T> {
    type Output = Self;

    fn clip_by_rect(&self, rect: &Aabb<T>) -> Option<Self> {
        self.0
            .iter()
            .map(|g| g.clip_by_rect(rect))
            .collect::<Option<Vec<_>>>()
            .map(Self)
    }
}

impl<T: Real + ExactPredicates> ClipByRect<T> for Geometry<T> {
    type Output = Self;

    /// Points, lines and polygons become a `MultiPoint`, a `MultiLineString` and a
    /// `MultiPolygon`.
    fn clip_by_rect(&self, rect: &Aabb<T>) -> Option<Self> {
        Some(match self {
            Self::Point(g) => MultiPoint(alloc::vec![*g]).clip_by_rect(rect)?.into(),
            Self::LineString(g) => g.clip_by_rect(rect)?.into(),
            Self::Polygon(g) => g.clip_by_rect(rect)?.into(),
            Self::MultiPoint(g) => g.clip_by_rect(rect)?.into(),
            Self::MultiLineString(g) => g.clip_by_rect(rect)?.into(),
            Self::MultiPolygon(g) => g.clip_by_rect(rect)?.into(),
            Self::GeometryCollection(g) => g.clip_by_rect(rect)?.into(),
            _ => return None, // `Geometry` is non-exhaustive: types added later.
        })
    }
}
