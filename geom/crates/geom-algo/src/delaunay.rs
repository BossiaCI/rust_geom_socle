// SPDX-License-Identifier: MIT OR Apache-2.0
//! Delaunay triangulation, with or without imposed edges.
//!
//! Bowyer-Watson insertion, where the outside is covered by triangles too: they join each side
//! of the convex hull to an additional vertex, at infinity. Imposed edges then replace those
//! they cross (S. W. Sloan, "A fast algorithm for generating constrained Delaunay
//! triangulations", 1993).

use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::cmp::Ordering;

use geom_core::num::{CircleSide, ExactPredicates, Orientation, Predicate, Scalar};
use geom_core::{IndexedMesh, Point2, Polygon};

use crate::Error;
use crate::exact::{by_position, orient};

/// Triangles between points, such that no point is inside the circle through the corners of a
/// triangle. Among all triangulations, it avoids thin triangles best.
///
/// With imposed edges, a circle may contain points that are hidden from its triangle by such
/// an edge.
///
/// Vertices keep their positions in the list of points, so that other data, such as
/// altitudes, can follow them. Only the first of several equal points is used.
///
/// ```
/// use geom_algo::Delaunay;
/// use geom_core::Point;
///
/// let points = [[0, 0], [4, 0], [4, 3], [0, 3], [2, 1]].map(Point::new);
/// let triangulation = Delaunay::new(points.to_vec())?;
/// assert_eq!(triangulation.triangles().count(), 4);
/// assert_eq!(triangulation.hull().count(), 4);
/// # Ok::<(), geom_algo::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct Delaunay<T> {
    /// The vertex at infinity is the one after the last.
    points: Vec<Point2<T>>,
    /// For each point, the first one equal to it.
    first_equal: Vec<u32>,
    /// Half-edges: `2 i` and `2 i + 1` are the two directions of the same edge. This is the
    /// vertex where each starts.
    start: Vec<u32>,
    /// Next half-edge around the triangle on the left.
    next: Vec<u32>,
    /// Whether each edge is imposed.
    is_imposed: Vec<bool>,
    /// For each vertex, a half-edge that starts there.
    from: Vec<u32>,
}

const NONE: u32 = u32::MAX;

/// Position in a list. Never truncated: `usize` has at least 32 bits where `alloc` exists.
#[inline]
const fn at(i: u32) -> usize {
    i as usize
}

#[inline]
const fn twin(h: u32) -> u32 {
    h ^ 1
}

impl<T: ExactPredicates> Delaunay<T> {
    /// Triangulation of these points, in O(n log n) for usual points. Without any triangle if
    /// they are all on a line.
    ///
    /// If four points or more are on a circle without any other inside, several triangulations
    /// are right: the result is one of them, always the same.
    ///
    /// # Errors
    ///
    /// - [`Error::OutsideDomain`] if a coordinate is NaN or outside the domain of
    ///   [`incircle`](geom_core::num::incircle).
    /// - [`Error::TooManyPoints`] beyond about 700 million points.
    pub fn new(points: Vec<Point2<T>>) -> Result<Self, Error> {
        if !points.iter().all(is_in_domain) {
            return Err(Error::OutsideDomain);
        }
        let count = u32::try_from(points.len()).ok();
        // At most 6 half-edges per vertex.
        let count = count.filter(|n| *n < u32::MAX / 6 - 1);
        let count = count.ok_or(Error::TooManyPoints)?;

        let mut sorted: Vec<u32> = (0..count).collect();
        sorted.sort_unstable_by(|i, j| {
            by_position(&points[at(*i)], &points[at(*j)]).then_with(|| i.cmp(j))
        });
        let mut first_equal: Vec<u32> = (0..count).collect();
        sorted.dedup_by(|i, kept| {
            let is_equal = points[at(*i)] == points[at(*kept)];
            if is_equal {
                first_equal[at(*i)] = *kept;
            }
            is_equal
        });
        let mut result = Self {
            from: alloc::vec![NONE; points.len() + 1],
            start: Vec::with_capacity(6 * sorted.len()),
            next: Vec::with_capacity(6 * sorted.len()),
            is_imposed: Vec::new(),
            points,
            first_equal,
        };
        result.insert_all(&sorted);
        result.is_imposed = alloc::vec![false; result.start.len() / 2];
        Ok(result)
    }

    /// Triangulation of these points where each of these edges, given by the positions of its
    /// ends, is a side of triangles, or several in line if it goes through points.
    ///
    /// Edges must not cross: cut them first with
    /// [`split_at_intersections`](crate::split_at_intersections). They may overlap.
    ///
    /// If all points are on a line, there are no triangles, and so no [`edges`](Self::edges)
    /// either: imposed ones are lost.
    ///
    /// # Errors
    ///
    /// - Those of [`Delaunay::new`].
    /// - [`Error::InvalidIndex`] if an edge refers to a point that does not exist.
    /// - [`Error::CrossingEdges`] if two edges cross elsewhere than at a point of the list.
    ///
    /// ```
    /// use geom_algo::Delaunay;
    /// use geom_core::Point;
    ///
    /// let points = [[0, 0], [9, -1], [18, 0], [9, 1]].map(Point::new);
    /// let long_edge = [[0, 2]];
    /// let triangulation = Delaunay::with_edges(points.to_vec(), &long_edge)?;
    /// assert!(triangulation.edges().any(|(ends, is_imposed)| is_imposed && ends == [0, 2]));
    /// # Ok::<(), geom_algo::Error>(())
    /// ```
    pub fn with_edges(points: Vec<Point2<T>>, edges: &[[u32; 2]]) -> Result<Self, Error> {
        let mut result = Self::new(points)?;
        if edges
            .iter()
            .flatten()
            .any(|i| at(*i) >= result.points.len())
        {
            return Err(Error::InvalidIndex);
        }
        for ends in edges {
            let [a, b] = ends.map(|i| result.first_equal[at(i)]);
            result.impose(a, b)?;
        }
        Ok(result)
    }

    // Insertion ---------------------------------------------------------------------------

    /// Inserts distinct points, sorted by position.
    fn insert_all(&mut self, sorted: &[u32]) {
        let mut order = insertion_order(&self.points, sorted);
        let [a, b, ..] = order[..] else {
            return;
        };
        let turn = |v: &u32| orient(self.point(a), self.point(b), self.point(*v));
        let Some(third) = order.iter().position(|v| turn(v) != Orientation::Collinear) else {
            return; // All on a line.
        };
        let c = order.remove(third);
        let [a, b] = if turn(&c) == Orientation::CounterClockwise {
            [a, b]
        } else {
            [b, a]
        };
        // The triangle, and one outside each side. Edges 0, 1, 2 are the sides, and 3, 4, 5
        // go from each corner to infinity.
        let infinity = self.infinity();
        for (v, w) in [(a, b), (b, c), (c, a)] {
            self.start.extend([v, w]);
        }
        for v in [a, b, c] {
            self.start.extend([v, infinity]);
        }
        self.next = alloc::vec![0; 12];
        self.join(0, 2, 4);
        for i in 0..3 {
            let following = (i + 1) % 3;
            // From the end of the side to its start, then to infinity and back.
            self.join(2 * i + 1, 6 + 2 * i, 7 + 2 * following);
        }
        for h in 0..12 {
            self.from[at(self.start[at(h)])] = h;
        }

        let mut work = Work::default();
        let mut last = 0;
        for v in &order[2..] {
            last = self.insert(*v, last, &mut work);
        }
    }

    /// Makes a triangle of three half-edges.
    fn join(&mut self, a: u32, b: u32, c: u32) {
        self.next[at(a)] = b;
        self.next[at(b)] = c;
        self.next[at(c)] = a;
    }

    /// Inserts a vertex, starting the search from a triangle. Returns one of its edges.
    fn insert(&mut self, v: u32, near: u32, work: &mut Work) -> u32 {
        let p = self.point(v);
        let first = self.find(p, near);
        // Removes the triangles whose circle contains the point. They have no vertex inside
        // them, so that each is reached only once, and their outline comes in order.
        work.clear();
        let second = self.next(first);
        work.todo.extend([self.next(second), second, first]);
        while let Some(h) = work.todo.pop() {
            let other = twin(h);
            if self.is_in_circle(p, other) {
                let second = self.next(other);
                work.todo.extend([self.next(second), second]);
                work.free.push(h & !1);
            } else {
                work.outline.push(h);
            }
        }
        // Joins the point to their outline.
        for h in &work.outline {
            let to_start = work.free.pop().unwrap_or_else(|| {
                self.start.extend([NONE; 2]);
                self.next.extend([NONE; 2]);
                u32::try_from(self.start.len() - 2).unwrap_or(NONE) // Checked at first.
            });
            let u = self.start[at(*h)];
            self.start[at(to_start)] = v;
            self.start[at(twin(to_start))] = u;
            self.from[at(u)] = *h;
            work.spokes.push(to_start);
        }
        let following = work.spokes.iter().cycle().skip(1);
        for ((h, spoke), following) in work.outline.iter().zip(&work.spokes).zip(following) {
            self.join(*spoke, *h, twin(*following));
        }
        self.from[at(v)] = work.spokes[0];
        work.spokes[0]
    }

    /// A triangle that contains the point, or a triangle at infinity that sees it.
    fn find(&self, p: Point2<T>, near: u32) -> u32 {
        let mut h = near;
        if let Some(side) = self.hull_side(h) {
            h = twin(side);
        }
        if !self.is_left_of(p, h) {
            h = twin(h);
        }
        // The point is now to the left of `h`, or on its line. From one triangle to the next,
        // no cycle is possible in a Delaunay triangulation.
        loop {
            if self.hull_side(h).is_some() {
                return h;
            }
            let second = self.next(h);
            let third = self.next(second);
            let is_behind = |h: &u32| self.turn(*h, p) == Orientation::Clockwise;
            let Some(side) = [second, third].into_iter().find(is_behind) else {
                return h;
            };
            h = twin(side);
        }
    }

    fn turn(&self, h: u32, p: Point2<T>) -> Orientation {
        orient(self.point(self.start(h)), self.point(self.end(h)), p)
    }

    fn is_left_of(&self, p: Point2<T>, h: u32) -> bool {
        self.turn(h, p) != Orientation::Clockwise
    }

    /// Whether a point is inside the circle of the triangle to the left of a half-edge. At
    /// infinity, the circle is the half-plane outside the side, and the side itself.
    fn is_in_circle(&self, p: Point2<T>, h: u32) -> bool {
        if let Some(side) = self.hull_side(h) {
            let [a, b] = [self.start(side), self.end(side)].map(|v| self.point(v));
            return match orient(a, b, p) {
                Orientation::CounterClockwise => true,
                Orientation::Clockwise => false,
                Orientation::Collinear => by_position(&a, &p) == by_position(&p, &b),
            };
        }
        self.circle_side(h, p) == CircleSide::Inside
    }

    /// Side of the circle of a triangle that is not at infinity.
    fn circle_side(&self, h: u32, p: Point2<T>) -> CircleSide {
        let [a, b, c] = self.corners(h).map(|v| self.point(v).to_array());
        T::incircle_unchecked(a, b, c, p.to_array())
    }

    // Imposed edges -----------------------------------------------------------------------

    /// Makes the segment between two vertices a side of triangles.
    fn impose(&mut self, mut a: u32, b: u32) -> Result<(), Error> {
        while a != b {
            a = self.impose_part(a, b)?;
        }
        Ok(())
    }

    /// Same, up to the first vertex on the way, which is returned.
    fn impose_part(&mut self, a: u32, b: u32) -> Result<u32, Error> {
        let (pa, pb) = (self.point(a), self.point(b));
        let side = |s: &Self, v: u32| orient(pa, pb, s.point(v));
        let is_ahead = |p: &Point2<T>| by_position(&pa, p) == by_position(&pa, &pb);
        if self.start.is_empty() {
            // All on a line: there are no edges.
            return Ok(b);
        }

        // The edge that leaves in this direction, or else the first one that is crossed. Edges
        // from a same vertex are often given in order around it: the search goes both ways, from
        // the last one found.
        let is_found = |h: u32| {
            let (u, opposite) = (self.end(h), self.next(h));
            let w = self.end(opposite);
            if u == self.infinity() {
                return None;
            }
            match side(self, u) {
                Orientation::Collinear => is_ahead(&self.point(u)).then_some(h),
                Orientation::Clockwise => (w != self.infinity()
                    && side(self, w) == Orientation::CounterClockwise)
                    .then_some(opposite),
                Orientation::CounterClockwise => None,
            }
        };
        let [mut left, mut right] = [self.from[at(a)]; 2];
        let found = loop {
            if let Some(h) = is_found(left).or_else(|| is_found(right)) {
                break h;
            }
            left = twin(self.next(self.next(left)));
            right = self.next(twin(right));
        };
        if self.start(found) == a {
            self.is_imposed[at(found / 2)] = true;
            self.from[at(a)] = found;
            return Ok(self.end(found));
        }
        let mut crossed = found;

        // Edges crossed up to the next vertex, each from right to left.
        let mut queue = VecDeque::new();
        let end = loop {
            if self.is_imposed[at(crossed / 2)] {
                return Err(Error::CrossingEdges);
            }
            queue.push_back(crossed);
            let second = self.next(twin(crossed));
            let v = self.end(second);
            crossed = match side(self, v) {
                Orientation::Collinear => break v,
                Orientation::Clockwise => self.next(second),
                Orientation::CounterClockwise => second,
            };
        };

        // Flips them until none is crossed.
        let mut changed = Vec::new();
        while let Some(h) = queue.pop_front() {
            if !self.can_flip(h) {
                queue.push_back(h);
                continue;
            }
            self.flip(h);
            let ends = [self.start(h), self.end(h)];
            if ends == [a, end] || ends == [end, a] {
                self.is_imposed[at(h / 2)] = true;
                continue;
            }
            let [s, t] = ends.map(|v| side(self, v));
            if s != Orientation::Collinear && s == t.reversed() {
                queue.push_back(h);
            } else {
                changed.push(h);
            }
        }
        self.restore(changed);
        Ok(end)
    }

    /// Flips edges, and those around them, until each circle is empty again.
    fn restore(&mut self, mut edges: Vec<u32>) {
        while let Some(h) = edges.pop() {
            let sides = [self.hull_side(h), self.hull_side(twin(h))];
            if self.is_imposed[at(h / 2)] || sides != [None; 2] {
                continue;
            }
            let opposite = self.point(self.apex(twin(h)));
            if self.circle_side(h, opposite) == CircleSide::Inside {
                let around = [h, twin(h)].map(|h| [self.next(h), self.next(self.next(h))]);
                self.flip(h);
                edges.extend(around.as_flattened());
            }
        }
    }

    /// Whether the two triangles of an edge make a convex shape, without a flat corner.
    fn can_flip(&self, h: u32) -> bool {
        let [a, b, c, d] =
            [self.start(h), self.end(h), self.apex(h), self.apex(twin(h))].map(|v| self.point(v));
        orient(a, d, c) == Orientation::CounterClockwise
            && orient(d, b, c) == Orientation::CounterClockwise
    }

    /// Replaces an edge by the other diagonal of its two triangles.
    fn flip(&mut self, h: u32) {
        let t = twin(h);
        let [h1, t1] = [h, t].map(|h| self.next(h));
        let [h2, t2] = [h1, t1].map(|h| self.next(h));
        let [a, b] = [self.start(h), self.start(t)];
        self.from[at(a)] = t1;
        self.from[at(b)] = h1;
        self.start[at(h)] = self.start(t2);
        self.start[at(t)] = self.start(h2);
        self.join(t1, h, h2);
        self.join(t2, h1, t);
    }

    /// Marks the half-edges whose triangle is inside the surface that the imposed edges
    /// surround: those separated from the outside by an odd number of them.
    fn inside(&self) -> Vec<bool> {
        let mut is_inside = alloc::vec![false; self.start.len()];
        let mut is_done = is_inside.clone();
        let mut todo = Vec::new();
        if !self.start.is_empty() {
            todo.push((self.from[at(self.infinity())], false));
        }
        while let Some((h, value)) = todo.pop() {
            if is_done[at(h)] {
                continue;
            }
            let second = self.next(h);
            for h in [h, second, self.next(second)] {
                is_done[at(h)] = true;
                is_inside[at(h)] = value;
                if !is_done[at(twin(h))] {
                    todo.push((twin(h), value != self.is_imposed[at(h / 2)]));
                }
            }
        }
        is_inside
    }
}

impl<T> Delaunay<T> {
    fn infinity(&self) -> u32 {
        u32::try_from(self.points.len()).unwrap_or(NONE) // Checked at first.
    }

    #[inline]
    fn start(&self, h: u32) -> u32 {
        self.start[at(h)]
    }

    #[inline]
    fn end(&self, h: u32) -> u32 {
        self.start[at(twin(h))]
    }

    #[inline]
    fn next(&self, h: u32) -> u32 {
        self.next[at(h)]
    }

    /// Corners of the triangle to the left of a half-edge, counterclockwise.
    fn corners(&self, h: u32) -> [u32; 3] {
        [self.start(h), self.end(h), self.apex(h)]
    }

    /// Third corner of the triangle to the left of a half-edge.
    fn apex(&self, h: u32) -> u32 {
        self.end(self.next(h))
    }

    /// For a triangle at infinity, its side on the hull, seen from outside.
    #[inline]
    fn hull_side(&self, h: u32) -> Option<u32> {
        let infinity = self.infinity();
        let second = self.next(h);
        let third = self.next(second);
        if self.start(h) == infinity {
            Some(second)
        } else if self.start(second) == infinity {
            Some(third)
        } else if self.start(third) == infinity {
            Some(h)
        } else {
            None
        }
    }

    fn half_edges(&self) -> impl Iterator<Item = u32> + use<T> {
        0..u32::try_from(self.start.len()).unwrap_or(NONE) // Checked at first.
    }

    /// One half-edge per triangle that is not at infinity.
    pub(crate) fn faces(&self) -> impl Iterator<Item = u32> + '_ {
        self.half_edges().filter(|h| {
            let second = self.next(*h);
            *h < second && *h < self.next(second) && self.hull_side(*h).is_none()
        })
    }

    /// Positions of the corners of each triangle, counterclockwise.
    pub fn triangles(&self) -> impl Iterator<Item = [u32; 3]> + '_ {
        self.faces().map(|h| self.corners(h))
    }

    /// Positions of the ends of each edge, smallest first, and whether it is imposed.
    pub fn edges(&self) -> impl Iterator<Item = ([u32; 2], bool)> + '_ {
        let edges = self.half_edges().step_by(2);
        edges.filter_map(|h| {
            let (a, b) = (self.start(h), self.end(h));
            let is_finite = a != self.infinity() && b != self.infinity();
            is_finite.then(|| ([a.min(b), a.max(b)], self.is_imposed[at(h / 2)]))
        })
    }

    /// Positions of the points on the convex hull, counterclockwise, those on its sides
    /// included. Empty if there are no triangles.
    pub fn hull(&self) -> impl Iterator<Item = u32> + '_ {
        let first = self.from.last().copied().filter(|h| *h != NONE);
        // Triangles at infinity, clockwise around it.
        let around = core::iter::successors(first, move |h| {
            let following = self.next(twin(*h));
            (Some(following) != first).then_some(following)
        });
        around.map(|h| self.end(h))
    }
}

impl<T: Scalar> Delaunay<T> {
    #[inline]
    fn point(&self, v: u32) -> Point2<T> {
        self.points[at(v)]
    }

    /// The points, as they were given.
    #[must_use]
    pub fn points(&self) -> &[Point2<T>] {
        &self.points
    }

    /// The same triangles as a mesh. Points that are repeated remain, unused.
    #[must_use]
    pub fn to_mesh(&self) -> IndexedMesh<T> {
        mesh(self.points.clone(), self.triangles().collect())
    }
}

fn mesh<T: Scalar>(vertices: Vec<Point2<T>>, triangles: Vec<[u32; 3]>) -> IndexedMesh<T> {
    IndexedMesh::new(vertices, triangles)
        .unwrap_or_else(|_| unreachable!("triangles only refer to the points"))
}

fn is_in_domain<T: ExactPredicates>(p: &Point2<T>) -> bool {
    let is_valid = |x: &T| x.is_in_domain(Predicate::Incircle);
    p.as_array().iter().all(is_valid)
}

/// Lists used by each insertion.
#[derive(Default)]
struct Work {
    todo: Vec<u32>,
    /// Outline of the triangles to remove, counterclockwise.
    outline: Vec<u32>,
    /// Edges that are not used any more.
    free: Vec<u32>,
    /// Edges from the new point to the start of each edge of the outline.
    spokes: Vec<u32>,
}

impl Work {
    /// There is always more use for free edges than there are: none remains.
    fn clear(&mut self) {
        self.todo.clear();
        self.outline.clear();
        self.spokes.clear();
    }
}

/// Order that makes insertion fast, for points sorted by position: groups chosen at random,
/// each about twice as large as the previous one, and in each, a path from neighbor to
/// neighbor (N. Amenta, S. Choi, G. Rote, "Incremental constructions con BRIO", 2003).
fn insertion_order<T: ExactPredicates>(points: &[Point2<T>], sorted: &[u32]) -> Vec<u32> {
    let mut groups: Vec<Vec<u32>> = Vec::new();
    for (v, number) in sorted.iter().zip(1_u64..) {
        // SplitMix64. Always the same result for the same points.
        let z = number.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let group = at((z ^ (z >> 31)).trailing_zeros());
        if group >= groups.len() {
            groups.resize(group + 1, Vec::new());
        }
        groups[group].push(*v);
    }
    let mut order = Vec::with_capacity(sorted.len());
    for mut group in groups.into_iter().rev() {
        // Vertical strips, up then down. This width makes the path shortest.
        let strip = (3 * group.len()).isqrt() + 1;
        for (i, strip) in group.chunks_mut(strip).enumerate() {
            let y = |v: &u32| points[at(*v)].y();
            strip.sort_unstable_by(|v, w| {
                let order = y(v).partial_cmp(&y(w)).unwrap_or(Ordering::Equal);
                if i % 2 == 0 { order } else { order.reverse() }
            });
        }
        order.extend(group);
    }
    order
}

/// Cuts a polygon into triangles as little thin as possible, all counterclockwise, without
/// adding points: the constrained Delaunay triangulation.
///
/// Same result as [`triangulate`](crate::triangulate), except for the choice of the triangles,
/// and much faster for large polygons: in O(n log n) for usual shapes.
///
/// The polygon must be [valid](crate::Validate). Holes may touch the outer ring or each other.
///
/// # Errors
///
/// - [`Error::OutsideDomain`] if a coordinate is NaN or outside the domain of
///   [`incircle`](geom_core::num::incircle).
/// - [`Error::InvalidPolygon`] if sides cross elsewhere than at a vertex of the polygon. Other
///   invalid polygons do not give an error: use [`Validate`](crate::Validate) first.
/// - [`Error::TooManyPoints`] beyond about 700 million points.
///
/// ```
/// use geom_algo::triangulate_delaunay;
/// use geom_core::{Aabb, Area, Point, Polygon};
///
/// let square = Aabb::from_corners(Point::new([0.0, 0.0]), Point::new([2.0, 2.0]));
/// let mesh = triangulate_delaunay(&Polygon::from(square))?;
/// assert_eq!(mesh.triangles().len(), 2);
/// assert_eq!(mesh.area(), 4.0);
/// # Ok::<(), geom_algo::Error>(())
/// ```
pub fn triangulate_delaunay<T: ExactPredicates>(
    polygon: &Polygon<T>,
) -> Result<IndexedMesh<T>, Error> {
    let rings = || polygon.rings().iter().map(|ring| ring.points());
    // Before any sort: NaN has no order.
    if !rings().flatten().all(is_in_domain) {
        return Err(Error::OutsideDomain);
    }
    let mut points: Vec<_> = rings().flatten().copied().collect();
    points.sort_unstable_by(by_position);
    points.dedup();
    let index = |p: &Point2<T>| {
        let position = points.binary_search_by(|q| by_position(q, p));
        u32::try_from(position.unwrap_or_default()).unwrap_or(NONE)
    };
    let mut edges = Vec::new();
    for ring in rings() {
        let ring: Vec<u32> = ring.iter().map(index).collect();
        edges.extend(ring.windows(2).map(|ends| [ends[0], ends[1]]));
    }
    let result = Delaunay::with_edges(points, &edges).map_err(|e| match e {
        Error::CrossingEdges => Error::InvalidPolygon,
        e => e,
    })?;
    let is_inside = result.inside();
    let faces = result.faces().filter(|h| is_inside[at(*h)]);
    let triangles = faces.map(|h| result.corners(h)).collect();
    Ok(mesh(result.points, triangles))
}

// Voronoi ---------------------------------------------------------------------------------

/// An edge of the triangulation as a Voronoi diagram sees it.
pub(crate) struct Neighbors {
    /// Positions of the two points.
    pub(crate) points: [u32; 2],
    /// Positions, in [`Delaunay::circles`], of the circles on the right and on the left of
    /// the edge between them. `None` on the hull.
    pub(crate) circles: [Option<u32>; 2],
}

impl<T: ExactPredicates> Delaunay<T> {
    /// Corners of a triangle for each circle, where triangles with the same circle count for
    /// one; and the edges, except those between triangles with the same circle.
    pub(crate) fn circles(&self) -> (Vec<[u32; 3]>, Vec<Neighbors>) {
        let mut circles = Vec::new();
        let mut circle_of = alloc::vec![NONE; self.start.len()];
        let mut todo = Vec::new();
        for face in self.faces() {
            if circle_of[at(face)] != NONE {
                continue;
            }
            let circle = u32::try_from(circles.len()).unwrap_or(NONE); // Fewer than edges.
            circles.push(self.corners(face));
            todo.push(face);
            while let Some(h) = todo.pop() {
                if circle_of[at(h)] != NONE {
                    continue;
                }
                let second = self.next(h);
                for h in [h, second, self.next(second)] {
                    circle_of[at(h)] = circle;
                    let other = twin(h);
                    if self.hull_side(other).is_none()
                        && self.circle_side(h, self.point(self.apex(other))) == CircleSide::On
                    {
                        todo.push(other);
                    }
                }
            }
        }
        let edges = self.half_edges().step_by(2).filter_map(|h| {
            let points = [self.start(h), self.end(h)];
            let circles = [twin(h), h].map(|h| circle_of[at(h)]);
            let is_side = points.contains(&self.infinity()) || circles[0] == circles[1];
            (!is_side).then(|| Neighbors {
                points,
                circles: circles.map(|c| (c != NONE).then_some(c)),
            })
        });
        (circles, edges.collect())
    }

    /// Whether a point is the first one of those equal to it.
    pub(crate) fn is_first(&self, v: usize) -> bool {
        u32::try_from(v) == Ok(self.first_equal[v])
    }
}
