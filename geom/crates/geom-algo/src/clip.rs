// SPDX-License-Identifier: MIT OR Apache-2.0
//! Parts of geometries inside a box.

use alloc::vec::Vec;
use core::cmp::Ordering;

use geom_core::num::{ExactPredicates, Orientation, Predicate, Real};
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
    /// Both polygons on either side of a common line get the same new points, and so do both
    /// boxes on either side of a common side.
    ///
    /// Sides belong to the box: points and parts of lines on them are kept, in both boxes if
    /// they share the side. Lines that only touch the box at a point, and polygons that only
    /// touch it, are left out.
    #[must_use]
    fn clip_by_rect(&self, rect: &Aabb<T>) -> Option<Self::Output>;
}

fn is_supported<T: ExactPredicates>(rect: &Aabb<T>) -> bool {
    in_domain(&[rect.min(), rect.max()])
}

// --- Lines --------------------------------------------------------------------------------

/// Part of a segment inside a box, with whether each end is an end of the segment.
fn clip_segment<T: Real + ExactPredicates>(
    s: &Segment<T>,
    rect: &Aabb<T>,
) -> Option<(Segment<T>, [bool; 2])> {
    if !has_part_inside(s, rect) {
        return None;
    }
    let (start, end) = (entry(s, rect), entry(&Segment::new(s.end, s.start), rect));
    let part = Segment::new(start.unwrap_or(s.start), end.unwrap_or(s.end));
    // The ends may be rounded to the same point.
    (part.start != part.end).then_some((part, [start.is_none(), end.is_none()]))
}

/// Whether more than one point of a segment is in the box. Exact.
fn has_part_inside<T: Real + ExactPredicates>(s: &Segment<T>, rect: &Aabb<T>) -> bool {
    let (a, b) = (s.start, s.end);
    if rect.covers(&a) && rect.covers(&b) {
        return a != b;
    }
    let mut is_parallel = false;
    for axis in 0..2 {
        let from = a[axis].min(b[axis]).max(rect.min()[axis]);
        let to = a[axis].max(b[axis]).min(rect.max()[axis]);
        let is_constant = a[axis] == b[axis];
        if from > to || (from == to && !is_constant) {
            return false;
        }
        is_parallel |= is_constant;
    }
    // Any other line goes through the inside if it has corners on both sides.
    let sides = rect.corners().map(|corner| orient(a, b, corner));
    is_parallel
        || (sides.contains(&Orientation::Clockwise)
            && sides.contains(&Orientation::CounterClockwise))
}

/// Point where a segment with a part inside the box enters it, or `None` if it starts inside.
fn entry<T: Real + ExactPredicates>(s: &Segment<T>, rect: &Aabb<T>) -> Option<Point2<T>> {
    let limit = |axis: usize| {
        let (x, min, max) = (s.start[axis], rect.min()[axis], rect.max()[axis]);
        (x < min).then_some(min).or((x > max).then_some(max))
    };
    let (axis, limit) = match (limit(0), limit(1)) {
        (None, None) => return None,
        (Some(x), None) => (0, x),
        (None, Some(y)) => (1, y),
        (Some(x), Some(y)) => {
            // The last line reached, hence the side of their common point.
            let corner = Point2::new([x, y]);
            let is_rising = (s.start.x() < s.end.x()) == (s.start.y() < s.end.y());
            match orient(s.start, s.end, corner) {
                Orientation::Collinear => return Some(corner),
                side if (side == Orientation::CounterClockwise) == is_rising => (1, y),
                _ => (0, x),
            }
        }
    };
    Some(cross(s, axis, limit).0)
}

/// Point where a segment crosses a line parallel to an axis, and whether the exact coordinate
/// is less or more than the rounded one.
///
/// The result only depends on the exact crossing: it is the same from any part of the
/// segment, in both directions. The other coordinate is the largest number in the domain of
/// `orient2d` not above the exact one. Crossings thus keep their order.
fn cross<T: Real + ExactPredicates>(
    s: &Segment<T>,
    axis: usize,
    limit: T,
) -> (Point2<T>, Ordering) {
    let (a, b) = if s.start[axis] < s.end[axis] {
        (s.start, s.end)
    } else {
        (s.end, s.start)
    };
    let other = 1 - axis;
    let at = |x: T| {
        let is_supported = x.is_in_domain(Predicate::Orient2d);
        let mut p = a;
        // Within the segment, only numbers close to zero are outside the domain.
        (p[axis], p[other]) = (limit, if is_supported { x } else { T::zero() });
        p
    };
    let (min, max) = (a[other].min(b[other]), a[other].max(b[other]));
    if min == max {
        return (at(min), Ordering::Equal);
    }
    let exact_compared_to = |x: T| match (orient(a, b, at(x)), axis) {
        (Orientation::Collinear, _) => Ordering::Equal,
        (Orientation::CounterClockwise, 0) | (Orientation::Clockwise, 1) => Ordering::Less,
        _ => Ordering::Greater,
    };
    let is_above = |x: T| exact_compared_to(x).is_lt();

    // Two values around the crossing, starting from an estimate, usually the result or next
    // to it.
    let x = estimate(a, b, axis, limit)[other].max(min).min(max);
    let two = T::one() + T::one();
    let (mut low, mut high) = (x, x);
    if is_above(x) {
        low = x.next_down();
        let mut step = x - low;
        while is_above(low) {
            high = low;
            step = step * two;
            low = (low - step).max(min);
        }
    } else if x < max {
        high = x.next_up();
        let mut step = high - x;
        while !is_above(high) {
            low = high;
            if high == max {
                break;
            }
            step = step * two;
            high = (high + step).min(max);
        }
    }
    while low.next_up() < high {
        let middle = low / two + high / two;
        let middle = middle.max(low.next_up()).min(high.next_down());
        if is_above(middle) {
            high = middle;
        } else {
            low = middle;
        }
    }
    (at(low), exact_compared_to(low))
}

/// Rounded crossing, for `a` before `b` along the axis.
fn estimate<T: Real>(a: Point2<T>, b: Point2<T>, axis: usize, limit: T) -> Point2<T> {
    let (mut from_a, mut to_b) = (limit - a[axis], b[axis] - limit);
    let mut length = b[axis] - a[axis];
    if !length.is_finite() {
        // Halves first: the difference of two huge coordinates overflows.
        let half = |x: T| x / (T::one() + T::one());
        from_a = half(limit) - half(a[axis]);
        to_b = half(b[axis]) - half(limit);
        length = half(b[axis]) - half(a[axis]);
    }
    // From the closest end, to lose fewer digits.
    if from_a <= to_b {
        a.lerp(b, from_a / length)
    } else {
        b.lerp(a, to_b / length)
    }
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
        if !is_supported(rect) {
            return None;
        }
        let mut lines = Vec::new();
        for line in &self.0 {
            lines.extend(line.clip_by_rect(rect)?.0);
        }
        Some(Self(lines))
    }
}

// --- Polygons -----------------------------------------------------------------------------

/// Point of a path, and the side that starts there.
///
/// Positions are compared before rounding: a point rounded on a side of the box may be strictly
/// inside or outside.
#[derive(Clone, Copy)]
struct Vertex<T> {
    point: Point2<T>,
    /// Exact y compared to the rounded one.
    exact_y: Ordering,
    /// Side of the original polygon that contains this one. Every crossing is computed from
    /// it, and not from ends already rounded. `None` for sides made along the box.
    source: Option<Segment<T>>,
}

/// Closed path, the first point not repeated.
type Path<T> = Vec<Vertex<T>>;

fn to_ring<T: Real>(path: &Path<T>) -> Option<LinearRing<T>> {
    LinearRing::from_open(path.iter().map(|v| v.point).collect()).ok()
}

/// Removes repeated points.
fn clean<T: Real>(path: &mut Path<T>) {
    path.dedup_by(|v, before| {
        let is_same = v.point == before.point;
        if is_same {
            before.source = v.source;
        }
        is_same
    });
    if path.first().map(|v| v.point) == path.last().map(|v| v.point) {
        path.pop();
    }
}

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

impl<T: Real + ExactPredicates> Side<T> {
    /// Point where the side of a path from `v` to `end` crosses this one.
    fn cross(&self, v: &Vertex<T>, end: &Vertex<T>) -> Vertex<T> {
        let source = v.source.unwrap_or(Segment::new(v.point, end.point));
        let (point, exact) = cross(&source, self.axis, self.limit);
        let exact_y = if self.axis == 0 {
            exact
        } else {
            Ordering::Equal
        };
        Vertex {
            point,
            exact_y,
            source: None,
        }
    }

    fn has_inside(&self, v: &Vertex<T>) -> bool {
        let rounded = v.point[self.axis].partial_cmp(&self.limit);
        let mut position = rounded.unwrap_or(Ordering::Equal);
        if self.axis == 1 {
            position = position.then(v.exact_y);
        }
        // A point on the line is outside: no special case is left.
        if self.keeps_larger {
            position.is_gt()
        } else {
            position.is_lt()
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
        let mut rings: Vec<_> = oriented.rings().iter().map(path).collect();
        split_where_rings_touch(&mut rings);
        let path = |ring: &Vec<Point2<T>>| {
            let ends = ring.iter().cycle().skip(1);
            let vertex = |(a, b): (&Point2<T>, &Point2<T>)| Vertex {
                point: *a,
                exact_y: Ordering::Equal,
                source: Some(Segment::new(*a, *b)),
            };
            ring.iter().zip(ends).map(vertex).collect()
        };
        let mut paths: Vec<Path<T>> = rings.iter().map(path).collect();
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
            Some(Polygon::new(
                to_ring(&piece.exterior)?,
                piece.holes.iter().filter_map(to_ring).collect(),
            ))
        };
        Some(MultiPolygon(
            pieces.into_iter().filter_map(polygon).collect(),
        ))
    }
}

/// Part of a path inside, from the point where it enters to the point where it leaves.
struct Chain<T> {
    points: Vec<Vertex<T>>,
}

/// Clips by one side, as in Sutherland–Hodgman. Instead of following the side from one part to
/// the next, which would link them by flat bridges, joins the points where the outline enters
/// and leaves in their order along the side.
fn clip_piece<T: Real + ExactPredicates>(piece: Piece<T>, side: &Side<T>) -> Vec<Piece<T>> {
    let mut chains = Vec::new();
    let mut keep_or_cut = |path: Path<T>| {
        let inside = path.iter().filter(|v| side.has_inside(v)).count();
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
        match to_ring(&path).and_then(|ring| ring.orientation()) {
            Some(Orientation::CounterClockwise) => pieces.push(Piece {
                exterior: path,
                holes: Vec::new(),
            }),
            Some(Orientation::Clockwise) => holes.push(path),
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
    let vertices: Vec<_> = paths.iter().flatten().copied().collect();
    for path in &paths {
        let first = points.len();
        points.extend(path.iter().map(|v| v.point));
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
    let vertex = |i: usize| Vertex {
        // The side that arrives at the following point.
        source: vertices[previous[following[i]]].source,
        ..vertices[i]
    };
    let path = |path: Vec<usize>| path.into_iter().map(vertex).collect();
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
                Orientation::CounterClockwise => Ordering::Less,
                Orientation::Clockwise => Ordering::Greater,
                Orientation::Collinear => Ordering::Equal,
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
    let Some(ring) = to_ring(exterior) else {
        return false;
    };
    let mut locations = hole.iter().filter_map(|v| ring.locate(&v.point));
    locations.find(|l| *l != Location::Boundary) == Some(Location::Inside)
}

/// Cuts a path that is partly inside into chains.
fn cut<T: Real + ExactPredicates>(path: &Path<T>, side: &Side<T>, chains: &mut Vec<Chain<T>>) {
    let is_inside = |v: &Vertex<T>| side.has_inside(v);
    // Starts outside, so that no chain is cut in two.
    let start = path.iter().position(|v| !is_inside(v)).unwrap_or(0);
    let vertices = || path[start..].iter().chain(&path[..=start]);
    let mut chain = Vec::new();
    for (before, v) in vertices().zip(vertices().skip(1)) {
        match (is_inside(before), is_inside(v)) {
            (false, true) => chain.push(Vertex {
                source: before.source,
                ..side.cross(before, v)
            }),
            (true, false) => {
                chain.push(side.cross(before, v));
                chains.push(Chain {
                    points: core::mem::take(&mut chain),
                });
            }
            _ => {}
        }
        if is_inside(v) {
            chain.push(*v);
        }
    }
}

/// Joins chains along the side into closed paths.
///
/// With the inside of the polygon on the left of its outline, the points met along the side
/// are in turn an entry and an exit, and the side is inside the polygon between them. The
/// exit at each rank is thus followed by the entry at the same rank.
fn join<T: Real + ExactPredicates>(chains: Vec<Chain<T>>, side: &Side<T>) -> Vec<Path<T>> {
    let sorted = |end: fn(&Chain<T>) -> Option<&Vertex<T>>| {
        let position = |i: &usize| end(&chains[*i]).map(|v| side.position(&v.point));
        let mut order: Vec<usize> = (0..chains.len()).collect();
        order.sort_by(|a, b| {
            position(a)
                .partial_cmp(&position(b))
                .unwrap_or(Ordering::Equal)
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
        clean(&mut path);
        if path.len() >= 3 {
            paths.push(path);
        }
    }
    paths
}

impl<T: Real + ExactPredicates> ClipByRect<T> for MultiPolygon<T> {
    type Output = Self;

    fn clip_by_rect(&self, rect: &Aabb<T>) -> Option<Self> {
        if !is_supported(rect) {
            return None;
        }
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
        if !is_supported(rect) {
            return None;
        }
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
