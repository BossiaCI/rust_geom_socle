// SPDX-License-Identifier: MIT OR Apache-2.0
//! Topological relations: DE-9IM matrix of two geometries.
//!
//! No point is constructed, so that rounding never changes the result. Around a point where
//! outlines meet, the order of the edges tells what is in the directions between them. This
//! covers every part of both geometries, except those that touch nothing: a single one of
//! their points is enough.

use alloc::vec::Vec;
use core::cmp::Ordering;
use core::fmt;

use geom_core::num::{ExactPredicates, Orientation, Real, Scalar};
use geom_core::{
    Aabb, Geometry, GeometryCollection, LineString, Location, MultiLineString, MultiPoint,
    MultiPolygon, Point2, Polygon, Segment,
};
use geom_index::{RTree, SpatialIndex};

use crate::exact::{by_angle, by_position, in_domain, orient};
use crate::intersection::intersect;
use crate::{Error, SegmentIntersection};

/// Dimension of what two geometries have in common, for each pair among the inside, the
/// boundary and the outside of both (DE-9IM).
///
/// The methods tell how the first geometry, A, relates to the second one, B. They are the
/// predicates of the OGC, and [`matches`](Self::matches) is for any other.
///
/// ```
/// use geom_algo::Relate;
/// use geom_core::{Aabb, LineString, Point, Polygon};
///
/// let square = Polygon::from(Aabb::from_corners(Point::new([0.0, 0.0]), Point::new([4.0, 4.0])));
/// let line = LineString::new(vec![Point::new([2.0, 2.0]), Point::new([6.0, 2.0])])?;
/// let relation = square.relate(&line)?;
/// assert!(relation.is_crosses() && !relation.is_contains());
/// assert_eq!(relation.to_string(), "1020F1102");
/// # Ok::<(), Box<dyn core::error::Error>>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct IntersectionMatrix([[Option<u8>; 3]; 3]);

fn rank(location: Location) -> usize {
    match location {
        Location::Inside => 0,
        Location::Boundary => 1,
        Location::Outside => 2,
    }
}

impl IntersectionMatrix {
    /// Dimension of the common part between a part of A and a part of B: 0 for points, 1 for
    /// lines, 2 for surfaces. `None` if there is none.
    #[must_use]
    pub fn get(&self, a: Location, b: Location) -> Option<u8> {
        self.0[rank(a)][rank(b)]
    }

    fn add(&mut self, a: Location, b: Location, dimension: u8) {
        let cell = &mut self.0[rank(a)][rank(b)];
        *cell = (*cell).max(Some(dimension));
    }

    /// Relation of B to A.
    #[must_use]
    pub fn transposed(&self) -> Self {
        Self([0, 1, 2].map(|i| [0, 1, 2].map(|j| self.0[j][i])))
    }

    /// Whether the matrix has this form: 9 characters, A first, each among `0`, `1`, `2`, `F`
    /// (nothing), `T` (something) and `*` (anything). False for any other text.
    #[must_use]
    pub fn matches(&self, pattern: &str) -> bool {
        let cells = self.0.as_flattened();
        pattern.len() == cells.len()
            && cells.iter().zip(pattern.bytes()).all(|(cell, c)| match c {
                b'*' => true,
                b'T' => cell.is_some(),
                b'F' => cell.is_none(),
                b'0'..=b'2' => *cell == Some(c - b'0'),
                _ => false,
            })
    }

    /// Dimensions of A and B. `None` if they are empty.
    fn dimensions(&self) -> [Option<u8>; 2] {
        // The inside of a geometry is somewhere, whatever the other one is.
        let first = |m: &Self| m.0[0].iter().copied().max().flatten();
        [first(self), first(&self.transposed())]
    }

    fn has(&self, a: usize, b: usize) -> bool {
        self.0[a][b].is_some()
    }

    /// No common point.
    #[must_use]
    pub fn is_disjoint(&self) -> bool {
        !self.is_intersects()
    }

    /// At least one common point.
    #[must_use]
    pub fn is_intersects(&self) -> bool {
        self.has(0, 0) || self.has(0, 1) || self.has(1, 0) || self.has(1, 1)
    }

    /// Common points, but none inside both.
    #[must_use]
    pub fn is_touches(&self) -> bool {
        !self.has(0, 0) && self.is_intersects()
    }

    /// Common inside, of a smaller dimension than the largest of both, and each has points
    /// outside the other; for a point or a line and something larger, only the smallest does.
    #[must_use]
    pub fn is_crosses(&self) -> bool {
        let [a, b] = self.dimensions();
        match a.cmp(&b) {
            Ordering::Less => self.has(0, 0) && self.has(0, 2),
            Ordering::Greater => self.has(0, 0) && self.has(2, 0),
            Ordering::Equal => a == Some(1) && self.0[0][0] == Some(0),
        }
    }

    /// Same dimension, also for the common inside, and each has points outside the other.
    #[must_use]
    pub fn is_overlaps(&self) -> bool {
        let [a, b] = self.dimensions();
        a == b && a.is_some() && self.0[0][0] == a && self.has(0, 2) && self.has(2, 0)
    }

    /// B is in A, and not only in its boundary.
    #[must_use]
    pub fn is_contains(&self) -> bool {
        self.has(0, 0) && !self.has(2, 0) && !self.has(2, 1)
    }

    /// A is in B, and not only in its boundary.
    #[must_use]
    pub fn is_within(&self) -> bool {
        self.transposed().is_contains()
    }

    /// No point of B is outside A. False if B is empty.
    #[must_use]
    pub fn is_covers(&self) -> bool {
        self.is_intersects() && !self.has(2, 0) && !self.has(2, 1)
    }

    /// No point of A is outside B. False if A is empty.
    #[must_use]
    pub fn is_covered_by(&self) -> bool {
        self.transposed().is_covers()
    }

    /// Same points, whatever their order and the way they are divided into parts.
    #[must_use]
    pub fn is_equal_topo(&self) -> bool {
        let is_one_empty = self.dimensions().contains(&None);
        let has_rest = self.has(0, 2) || self.has(1, 2) || self.has(2, 0) || self.has(2, 1);
        !has_rest && (self.has(0, 0) || is_one_empty)
    }
}

/// The usual text, such as `212101212`: A by rows, inside, boundary, then outside.
impl fmt::Display for IntersectionMatrix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .as_flattened()
            .iter()
            .try_for_each(|cell| match cell {
                Some(dimension) => write!(f, "{dimension}"),
                None => f.write_str("F"),
            })
    }
}

impl fmt::Debug for IntersectionMatrix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "IntersectionMatrix({self})")
    }
}

/// Topological relation between two geometries of any types.
///
/// The boundary of a line is made of its ends, unless they meet: for a `MultiLineString`, the
/// points where an odd number of lines end. Points have no boundary.
///
/// A collection is the union of its parts: a point of it on a side of one of its polygons is on
/// the boundary. [`Contains`](geom_core::Contains) looks at each part, and finds such a point inside.
pub trait Relate<T: Real + ExactPredicates> {
    /// Adds the parts of this geometry to a shape. Not to be called directly.
    #[doc(hidden)]
    fn add_to(&self, shape: &mut Shape<T>);

    /// DE-9IM matrix of this geometry and another one. Exact. In O((n + k) log n) for usual
    /// shapes, where k is the number of places where they meet.
    ///
    /// Polygons must be [valid](crate::Validate), and those of a collection must be so together,
    /// as in a `MultiPolygon`. If they overlap or share sides, use
    /// [`union_all`](crate::union_all) first.
    ///
    /// # Errors
    ///
    /// - [`Error::OutsideDomain`] if a coordinate is NaN or outside the domain of
    ///   [`orient2d`](geom_core::num::orient2d).
    /// - [`Error::MixedCollection`] if a collection has lines and polygons.
    fn relate(&self, other: &impl Relate<T>) -> Result<IntersectionMatrix, Error> {
        let (mut a, mut b) = (Shape::new(), Shape::new());
        self.add_to(&mut a);
        other.add_to(&mut b);
        Ok(compare(&a.finish()?, &b.finish()?))
    }
}

impl<T: Real + ExactPredicates> Relate<T> for Point2<T> {
    fn add_to(&self, shape: &mut Shape<T>) {
        shape.points.push(*self);
    }
}

impl<T: Real + ExactPredicates> Relate<T> for LineString<T> {
    fn add_to(&self, shape: &mut Shape<T>) {
        shape.add_path(self.segments(), false);
        if let (Some(start), Some(end)) = (self.points().first(), self.points().last()) {
            if self.points().iter().all(|p| p == start) {
                shape.points.push(*start); // Only a point.
            } else {
                shape.ends.extend([*start, *end]);
            }
        }
    }
}

impl<T: Real + ExactPredicates> Relate<T> for Polygon<T> {
    fn add_to(&self, shape: &mut Shape<T>) {
        for ring in self.clone().oriented().rings() {
            shape.add_path(ring.segments(), true);
        }
    }
}

macro_rules! relate_parts {
    ($($type:ident)*) => {$(
        impl<T: Real + ExactPredicates> Relate<T> for $type<T> {
            fn add_to(&self, shape: &mut Shape<T>) {
                self.0.iter().for_each(|part| part.add_to(shape));
            }
        }
    )*};
}
relate_parts!(MultiPoint MultiLineString MultiPolygon GeometryCollection);

impl<T: Real + ExactPredicates> Relate<T> for Geometry<T> {
    fn add_to(&self, shape: &mut Shape<T>) {
        match self {
            Self::Point(g) => g.add_to(shape),
            Self::LineString(g) => g.add_to(shape),
            Self::Polygon(g) => g.add_to(shape),
            Self::MultiPoint(g) => g.add_to(shape),
            Self::MultiLineString(g) => g.add_to(shape),
            Self::MultiPolygon(g) => g.add_to(shape),
            Self::GeometryCollection(g) => g.add_to(shape),
            _ => shape.is_supported = false, // Types added later.
        }
    }
}

// --- Shapes -------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct Edge<T> {
    segment: Segment<T>,
    /// Side of a surface, which is on its left, or part of a line.
    is_side: bool,
    /// Line or ring that contains it.
    path: usize,
}

/// Parts of a geometry. Public only because it is in a hidden method of [`Relate`].
#[derive(Debug)]
pub struct Shape<T: Scalar> {
    /// Sorted at the end, like `ends`.
    points: Vec<Point2<T>>,
    edges: Vec<Edge<T>>,
    paths: usize,
    /// Ends of lines. Those that are there an even number of times are removed at the end.
    ends: Vec<Point2<T>>,
    tree: RTree<T, usize>,
    /// Largest x of the edges.
    right: T,
    is_supported: bool,
}

impl<T: Real + ExactPredicates> Shape<T> {
    fn new() -> Self {
        Self {
            points: Vec::new(),
            edges: Vec::new(),
            paths: 0,
            ends: Vec::new(),
            tree: RTree::new(),
            right: T::zero(),
            is_supported: true,
        }
    }

    fn add_path(&mut self, segments: impl Iterator<Item = Segment<T>>, is_side: bool) {
        let count = self.edges.len();
        let path = self.paths;
        let edge = |segment| Edge {
            segment,
            is_side,
            path,
        };
        let segments = segments.filter(|s| s.start != s.end);
        self.edges.extend(segments.map(edge));
        self.paths += usize::from(self.edges.len() > count);
    }

    fn finish(mut self) -> Result<Self, Error> {
        let ends = self
            .edges
            .iter()
            .flat_map(|e| [&e.segment.start, &e.segment.end]);
        if !in_domain(self.points.iter().chain(ends)) {
            return Err(Error::OutsideDomain);
        }
        let is_mixed = self.edges.windows(2).any(|e| e[0].is_side != e[1].is_side);
        if !self.is_supported || is_mixed {
            return Err(Error::MixedCollection);
        }
        self.points.sort_unstable_by(by_position);
        self.points.dedup();
        self.ends.sort_unstable_by(by_position);
        let groups = self.ends.chunk_by(|p, q| p == q);
        let odd = groups.filter(|group| !group.len().is_multiple_of(2));
        self.ends = odd.map(|group| group[0]).collect();
        let boxes = self.edges.iter().enumerate();
        let boxes = boxes.map(|(i, e)| (Aabb::from_corners(e.segment.start, e.segment.end), i));
        self.tree = RTree::bulk_load(boxes.collect());
        let ends = self
            .edges
            .iter()
            .map(|e| e.segment.start.x().max(e.segment.end.x()));
        self.right = ends.reduce(T::max).unwrap_or(T::zero());
        Ok(self)
    }

    /// Edges that contain a point, with their positions.
    fn edges_at(&self, p: Point2<T>) -> impl Iterator<Item = (usize, &Edge<T>)> {
        let close = self.tree.query_aabb(Aabb::from_corners(p, p));
        close
            .map(|(_, i)| (*i, &self.edges[*i]))
            .filter(move |(_, e)| {
                orient(e.segment.start, e.segment.end, p) == Orientation::Collinear
            })
    }

    /// Edges that contain a point between their ends, with their highest end, sorted by its
    /// direction: those on a same line follow each other.
    fn edges_through(&self, p: Point2<T>) -> Vec<(Point2<T>, usize)> {
        let is_through = |e: &Edge<T>| e.segment.start != p && e.segment.end != p;
        let edges = self.edges_at(p).filter(|(_, e)| is_through(e));
        let mut result: Vec<_> = edges
            .map(|(i, e)| {
                let Segment { start, end } = e.segment;
                let is_down = by_position(&start, &end).is_gt();
                (if is_down { start } else { end }, i)
            })
            .collect();
        result.sort_unstable_by(|(q, _), (r, _)| by_angle(p, *q, *r));
        result
    }

    fn locate(&self, p: Point2<T>) -> Location {
        let contains = |list: &[Point2<T>]| list.binary_search_by(|q| by_position(q, &p)).is_ok();
        match self.edges_at(p).next() {
            Some((_, edge)) if edge.is_side || contains(&self.ends) => Location::Boundary,
            Some(_) => Location::Inside,
            None if contains(&self.points) => Location::Inside,
            None => self.locate_in_surface(p),
        }
    }

    /// For a point that is not on the outline.
    fn locate_in_surface(&self, p: Point2<T>) -> Location {
        // Edges are all sides, or all parts of lines.
        if !self.edges.first().is_some_and(|edge| edge.is_side) {
            return Location::Outside;
        }
        // Sides met by a horizontal ray to the right.
        let right = Point2::new([self.right.max(p.x()), p.y()]);
        let is_met = |edge: &&Edge<T>| {
            let (a, b) = (edge.segment.start, edge.segment.end);
            let is_up = b.y() > p.y();
            let expected = if is_up {
                Orientation::CounterClockwise
            } else {
                Orientation::Clockwise
            };
            (a.y() > p.y()) != is_up && orient(a, b, p) == expected
        };
        let close = self.tree.query_aabb(Aabb::from_corners(p, right));
        let count = close.map(|(_, i)| &self.edges[*i]).filter(is_met).count();
        if count.is_multiple_of(2) {
            Location::Outside
        } else {
            Location::Inside
        }
    }
}

// --- Comparison ---------------------------------------------------------------------------

/// What a geometry has in a direction from a point, if it has an edge there.
#[derive(Clone, Copy)]
enum Spoke {
    Line,
    /// Side of a surface, with whether it is on the left.
    Side {
        is_left_inside: bool,
    },
}

/// Directions around a point, counterclockwise, with what each geometry has there.
type Directions = [[Option<Spoke>; 2]];

fn compare<T: Real + ExactPredicates>(a: &Shape<T>, b: &Shape<T>) -> IntersectionMatrix {
    use Location::{Boundary, Inside, Outside};
    let mut matrix = IntersectionMatrix([[None; 3]; 3]);
    matrix.add(Outside, Outside, 2);

    let meetings = Meetings::new(a, b);
    for p in &meetings.points {
        add_point(&mut matrix, [a, b], *p);
    }
    for edges in &meetings.crossings {
        add_crossing(&mut matrix, [a, b], *edges, &meetings);
    }

    let shapes = [(a, b, &meetings.paths[0]), (b, a, &meetings.paths[1])];
    for (rank, (shape, other, is_touched)) in shapes.into_iter().enumerate() {
        let mut add = |of_shape, of_other, dimension| {
            if rank == 0 {
                matrix.add(of_shape, of_other, dimension);
            } else {
                matrix.add(of_other, of_shape, dimension);
            }
        };
        for p in &shape.points {
            add(shape.locate(*p), other.locate(*p), 0);
        }
        for p in &shape.ends {
            add(Boundary, other.locate(*p), 0);
        }
        // Paths that do not meet the other geometry.
        let mut last = None;
        for edge in &shape.edges {
            if last.replace(edge.path) == Some(edge.path) || is_touched[edge.path] {
                continue;
            }
            let location = other.locate_in_surface(edge.segment.start);
            add(Outside, location, 2);
            if edge.is_side {
                add(Boundary, location, 1);
                add(Inside, location, 2);
            } else {
                add(Inside, location, 1);
            }
        }
    }
    matrix
}

/// Places where the edges of two shapes meet.
struct Meetings<T> {
    /// Those that are ends of edges.
    points: Vec<Point2<T>>,
    /// Pairs of edges that cross elsewhere.
    crossings: Vec<[usize; 2]>,
    /// For each shape, the parts of its edges that are also on a line of the other one, with
    /// the position of the edge, sorted by it.
    overlaps: [Vec<(usize, Segment<T>)>; 2],
    /// For each shape, whether each path is touched by the other one.
    paths: [Vec<bool>; 2],
}

impl<T: Real + ExactPredicates> Meetings<T> {
    fn new(a: &Shape<T>, b: &Shape<T>) -> Self {
        let mut result = Self {
            points: Vec::new(),
            crossings: Vec::new(),
            overlaps: [Vec::new(), Vec::new()],
            paths: [a, b].map(|shape| alloc::vec![false; shape.paths]),
        };
        for (i, edge) in a.edges.iter().enumerate() {
            let s = &edge.segment;
            for (_, j) in b.tree.query_aabb(Aabb::from_corners(s.start, s.end)) {
                let other = &b.edges[*j];
                match intersect(s, &other.segment) {
                    SegmentIntersection::Disjoint => continue,
                    SegmentIntersection::Touching(p) => result.points.push(p),
                    SegmentIntersection::Crossing(_) => result.crossings.push([i, *j]),
                    SegmentIntersection::Overlapping(common) => {
                        result.points.extend([common.start, common.end]);
                        if !other.is_side {
                            result.overlaps[0].push((i, common));
                        }
                        if !edge.is_side {
                            result.overlaps[1].push((*j, common));
                        }
                    }
                }
                result.paths[0][edge.path] = true;
                result.paths[1][other.path] = true;
            }
        }
        result.points.sort_unstable_by(by_position);
        result.points.dedup();
        // Two edges may also cross exactly at the end of a third one.
        if !result.crossings.is_empty() {
            let mut known = Vec::new();
            for p in &result.points {
                let (through_a, through_b) = (a.edges_through(*p), b.edges_through(*p));
                let is_same = |(q, _): &(_, _), (r, _): &(_, _)| by_angle(*p, *q, *r).is_eq();
                for along_a in through_a.chunk_by(is_same) {
                    for along_b in through_b.chunk_by(is_same) {
                        // Those on a same line do not cross, and may share many points.
                        if is_same(&along_a[0], &along_b[0]) {
                            continue;
                        }
                        for (_, i) in along_a {
                            known.extend(along_b.iter().map(|(_, j)| [*i, *j]));
                        }
                    }
                }
            }
            known.sort_unstable();
            let is_new = |edges: &[usize; 2]| known.binary_search(edges).is_err();
            result.crossings.retain(is_new);
        }
        for list in &mut result.overlaps {
            list.sort_unstable_by_key(|(i, _)| *i);
        }
        result
    }
}

/// Adds what is at an end of an edge, and around it.
fn add_point<T: Real + ExactPredicates>(
    matrix: &mut IntersectionMatrix,
    shapes: [&Shape<T>; 2],
    p: Point2<T>,
) {
    let mut spokes = Vec::new();
    for (rank, shape) in shapes.into_iter().enumerate() {
        for (_, edge) in shape.edges_at(p) {
            let Segment { start, end } = edge.segment;
            for (target, is_forward) in [(end, true), (start, false)] {
                if target != p {
                    let spoke = if edge.is_side {
                        Spoke::Side {
                            is_left_inside: is_forward,
                        }
                    } else {
                        Spoke::Line
                    };
                    spokes.push((target, rank, spoke));
                }
            }
        }
    }
    spokes.sort_by(|(q, ..), (r, ..)| by_angle(p, *q, *r));
    let mut directions: Vec<[Option<Spoke>; 2]> = Vec::with_capacity(spokes.len());
    for group in spokes.chunk_by(|(q, ..), (r, ..)| by_angle(p, *q, *r).is_eq()) {
        let mut direction = [None; 2];
        for (_, rank, spoke) in group {
            direction[*rank] = Some(*spoke);
        }
        directions.push(direction);
    }
    matrix.add(shapes[0].locate(p), shapes[1].locate(p), 0);
    add_directions(matrix, &directions);
}

/// Adds what is around a crossing. Its position is not needed, and may not be a number that
/// exists.
fn add_crossing<T: Real + ExactPredicates>(
    matrix: &mut IntersectionMatrix,
    shapes: [&Shape<T>; 2],
    edges: [usize; 2],
    meetings: &Meetings<T>,
) {
    let [a, b] = [0, 1].map(|rank| &shapes[rank].edges[edges[rank]]);
    let locate = |edge: &Edge<T>| {
        if edge.is_side {
            Location::Boundary
        } else {
            Location::Inside
        }
    };
    matrix.add(locate(a), locate(b), 0);

    let forward = |edge: &Edge<T>, is_forward| {
        Some(if edge.is_side {
            Spoke::Side {
                is_left_inside: is_forward,
            }
        } else {
            Spoke::Line
        })
    };
    // A line of the other geometry may follow one of the edges there.
    let is_followed = |rank: usize, across: &Segment<T>| {
        let list = &meetings.overlaps[rank];
        let from = list.partition_point(|(i, _)| *i < edges[rank]);
        let parts = list[from..].iter().take_while(|(i, _)| *i == edges[rank]);
        let side = |p| orient(across.start, across.end, p);
        parts
            .map(|(_, s)| s)
            .any(|s| side(s.start) == side(s.end).reversed())
    };
    let along_a = is_followed(0, &b.segment).then_some(Spoke::Line);
    let along_b = is_followed(1, &a.segment).then_some(Spoke::Line);
    let is_b_leftwards =
        orient(a.segment.start, a.segment.end, b.segment.end) == Orientation::CounterClockwise;
    add_directions(
        matrix,
        &[
            [forward(a, true), along_a],
            [along_b, forward(b, is_b_leftwards)],
            [forward(a, false), along_a],
            [along_b, forward(b, !is_b_leftwards)],
        ],
    );
}

/// Adds what is in each direction around a point, and between them.
fn add_directions(matrix: &mut IntersectionMatrix, directions: &Directions) {
    // For each geometry, what is just after the last direction.
    let mut current = [0, 1].map(|rank| {
        let sides = directions.iter().rev().filter_map(|d| match d[rank] {
            Some(Spoke::Side { is_left_inside }) => Some(is_left_inside),
            _ => None,
        });
        sides.map(in_surface).next().unwrap_or(Location::Outside)
    });
    for direction in directions {
        let mut on = current;
        for rank in 0..2 {
            match direction[rank] {
                Some(Spoke::Line) => on[rank] = Location::Inside,
                Some(Spoke::Side { is_left_inside }) => {
                    on[rank] = Location::Boundary;
                    current[rank] = in_surface(is_left_inside);
                }
                None => {}
            }
        }
        matrix.add(on[0], on[1], 1);
        matrix.add(current[0], current[1], 2);
    }
}

fn in_surface(is_inside: bool) -> Location {
    if is_inside {
        Location::Inside
    } else {
        Location::Outside
    }
}
