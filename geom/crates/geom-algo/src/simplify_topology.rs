// SPDX-License-Identifier: MIT OR Apache-2.0
//! Simplification that keeps the topology: no new crossing, common sides stay common.
//!
//! All lines and rings make one network, where a corner used by several of them is there only
//! once. A corner is removed if the triangle with its neighbors contains no other point of the
//! network: no line can then cross the new side.

use alloc::collections::{BTreeMap, BTreeSet, BinaryHeap};
use alloc::vec::Vec;
use core::cmp::Ordering;

use geom_core::num::{ExactPredicates, Float, Orientation};
use geom_core::{
    Aabb, Geometry, GeometryCollection, LineString, LinearRing, MultiLineString, MultiPoint,
    MultiPolygon, Point2, Polygon,
};
use geom_index::{KdTree, SpatialIndex};

use crate::Error;
use crate::exact::{by_position, in_domain, orient};
use crate::simplify::triangle_area;

/// Removes corners without changing how lines and surfaces are placed.
///
/// Everything in the geometry is simplified together: use a [`GeometryCollection`] for
/// neighboring regions. They must have the same points along their common sides, which then stay
/// common: no gap and no overlap appears.
pub trait SimplifyTopology<T: Float + ExactPredicates>: Sized {
    /// Calls a function with each line or ring. Not to be called directly.
    #[doc(hidden)]
    fn for_each_path(&self, f: &mut dyn FnMut(Path<'_, T>));

    /// Same geometry, where each line and ring is replaced. Not to be called directly.
    #[doc(hidden)]
    #[must_use]
    fn with_paths(&self, next: &mut dyn FnMut() -> Vec<Point2<T>>) -> Self;

    /// Visvalingam–Whyatt: removes corners, the smallest first, while the triangle that a
    /// corner makes with its neighbors has an area less than `min_area`; except if this
    /// triangle contains another point.
    ///
    /// - The result is made of points of the original. Ends of lines stay, and so do points
    ///   where lines or sides separate, or touch another side between its ends.
    /// - No more corner can be removed: simplifying again changes nothing.
    /// - A valid geometry stays valid. Nothing disappears: the smallest ring is a triangle.
    /// - Lines only cross where they did before.
    ///
    /// In O(n log n) for usual shapes.
    ///
    /// # Errors
    ///
    /// [`Error::OutsideDomain`] if a coordinate is NaN or outside the domain of
    /// [`orient2d`](geom_core::num::orient2d).
    ///
    /// ```
    /// use geom_algo::SimplifyTopology;
    /// use geom_core::{GeometryCollection, LineString, Point};
    ///
    /// let path = |points: &[[f64; 2]]| {
    ///     LineString::new(points.iter().map(|p| Point::new(*p)).collect())
    /// };
    /// let river = path(&[[0.0, 0.0], [5.0, 2.0], [10.0, 0.0]])?;
    /// let city = Point::new([5.0, 1.0]);
    /// // The river must not jump over the city.
    /// let map = GeometryCollection(vec![river.clone().into(), city.into()]);
    /// assert_eq!(map.simplify_topology(100.0)?, map);
    /// assert_eq!(river.simplify_topology(100.0)?, path(&[[0.0, 0.0], [10.0, 0.0]])?);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    fn simplify_topology(&self, min_area: T) -> Result<Self, Error> {
        let mut network = Network::new(self)?;
        network.simplify(min_area);
        let mut paths = Vec::new();
        self.for_each_path(&mut |path| paths.push(network.kept(path)));
        let mut paths = paths.into_iter();
        Ok(self.with_paths(&mut || paths.next().unwrap_or_default()))
    }
}

/// Line or ring. Public only because it is in a hidden method of [`SimplifyTopology`].
#[derive(Debug, Clone, Copy)]
pub enum Path<'a, T> {
    Open(&'a [Point2<T>]),
    /// The first point is repeated at the end.
    Closed(&'a [Point2<T>]),
}

impl<'a, T> Path<'a, T> {
    fn points(self) -> &'a [Point2<T>] {
        match self {
            Self::Open(points) | Self::Closed(points) => points,
        }
    }
}

impl<T: Float + ExactPredicates> SimplifyTopology<T> for Point2<T> {
    fn for_each_path(&self, f: &mut dyn FnMut(Path<'_, T>)) {
        f(Path::Open(&[*self]));
    }

    fn with_paths(&self, next: &mut dyn FnMut() -> Vec<Self>) -> Self {
        next();
        *self
    }
}

impl<T: Float + ExactPredicates> SimplifyTopology<T> for LineString<T> {
    fn for_each_path(&self, f: &mut dyn FnMut(Path<'_, T>)) {
        f(Path::Open(self.points()));
    }

    fn with_paths(&self, next: &mut dyn FnMut() -> Vec<Point2<T>>) -> Self {
        // The ends are kept: never a single point.
        Self::new(next()).unwrap_or_else(|_| self.clone())
    }
}

impl<T: Float + ExactPredicates> SimplifyTopology<T> for Polygon<T> {
    fn for_each_path(&self, f: &mut dyn FnMut(Path<'_, T>)) {
        for ring in self.rings() {
            f(Path::Closed(ring.points()));
        }
    }

    fn with_paths(&self, next: &mut dyn FnMut() -> Vec<Point2<T>>) -> Self {
        // At least three corners are kept, unless the ring has fewer.
        let ring = |ring: &LinearRing<T>| LinearRing::new(next()).unwrap_or_else(|_| ring.clone());
        let mut rings = self.rings().iter().map(ring);
        match rings.next() {
            Some(exterior) => Self::new(exterior, rings.collect()),
            None => Self::empty(),
        }
    }
}

macro_rules! simplify_parts {
    ($($type:ident)*) => {$(
        impl<T: Float + ExactPredicates> SimplifyTopology<T> for $type<T> {
            fn for_each_path(&self, f: &mut dyn FnMut(Path<'_, T>)) {
                self.0.iter().for_each(|part| part.for_each_path(f));
            }

            fn with_paths(&self, next: &mut dyn FnMut() -> Vec<Point2<T>>) -> Self {
                Self(self.0.iter().map(|part| part.with_paths(next)).collect())
            }
        }
    )*};
}
simplify_parts!(MultiPoint MultiLineString MultiPolygon GeometryCollection);

macro_rules! simplify_geometry {
    ($($variant:ident)*) => {
        impl<T: Float + ExactPredicates> SimplifyTopology<T> for Geometry<T> {
            fn for_each_path(&self, f: &mut dyn FnMut(Path<'_, T>)) {
                match self {
                    $(Self::$variant(g) => g.for_each_path(f),)*
                    // `Geometry` is non-exhaustive: a variant added there must be added here.
                    _ => unreachable!("every geometry is made of points, lines and polygons"),
                }
            }

            fn with_paths(&self, next: &mut dyn FnMut() -> Vec<Point2<T>>) -> Self {
                match self {
                    $(Self::$variant(g) => Self::$variant(g.with_paths(next)),)*
                    _ => unreachable!("every geometry is made of points, lines and polygons"),
                }
            }
        }
    };
}
simplify_geometry!(Point LineString Polygon MultiPoint MultiLineString MultiPolygon GeometryCollection);

// --- Network ------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    /// Never seen.
    New,
    /// Between these two points, for all lines and rings.
    Corner([usize; 2]),
    /// End, or point where lines separate.
    Fixed,
    Removed,
}

struct Network<T> {
    /// Distinct points, sorted.
    points: Vec<Point2<T>>,
    states: Vec<State>,
    tree: KdTree<T, usize>,
    /// Sides between two fixed points, smallest position first.
    fixed_sides: BTreeSet<[usize; 2]>,
}

/// Corner waiting to be removed, the smallest first in a `BinaryHeap`.
struct Candidate<T> {
    area: T,
    corner: usize,
    /// When the area was computed. If they changed, the entry is outdated.
    neighbors: [usize; 2],
}

impl<T: Float> Ord for Candidate<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        let areas = other.area.partial_cmp(&self.area);
        // Ties are settled by position, for a result that does not depend on the heap.
        let areas = areas.unwrap_or(Ordering::Equal);
        areas.then_with(|| other.corner.cmp(&self.corner))
    }
}

impl<T: Float> PartialOrd for Candidate<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: Float> PartialEq for Candidate<T> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl<T: Float> Eq for Candidate<T> {}

impl<T: Float + ExactPredicates> Network<T> {
    fn new(geometry: &impl SimplifyTopology<T>) -> Result<Self, Error> {
        let mut points = Vec::new();
        geometry.for_each_path(&mut |path| points.extend_from_slice(path.points()));
        if !in_domain(&points) {
            return Err(Error::OutsideDomain);
        }
        points.sort_unstable_by(by_position);
        points.dedup();
        let places = points.iter().enumerate().map(|(i, p)| (*p, i));
        let mut network = Self {
            states: alloc::vec![State::New; points.len()],
            tree: KdTree::bulk_load(places.collect()),
            points,
            fixed_sides: BTreeSet::new(),
        };
        geometry.for_each_path(&mut |path| network.add(path));
        geometry.for_each_path(&mut |path| {
            for side in path.points().windows(2) {
                network.fix_contacts(side[0], side[1]);
            }
        });
        geometry.for_each_path(&mut |path| {
            for side in path.points().windows(2) {
                network.add_side(network.index(&side[0]), network.index(&side[1]));
            }
        });
        Ok(network)
    }

    fn index(&self, p: &Point2<T>) -> usize {
        let position = self.points.binary_search_by(|q| by_position(q, p));
        position.unwrap_or_default() // Always found.
    }

    fn add(&mut self, path: Path<'_, T>) {
        let mut path_points: Vec<usize> = path.points().iter().map(|p| self.index(p)).collect();
        path_points.dedup();
        let (Some(&first), Some(&last)) = (path_points.first(), path_points.last()) else {
            return;
        };
        match path {
            Path::Closed(_) if path_points.len() > 3 => {
                path_points.pop();
                // Before the first point, then after the last one.
                let end = path_points[path_points.len() - 1];
                path_points.insert(0, end);
                path_points.push(first);
            }
            _ => {
                self.states[first] = State::Fixed;
                self.states[last] = State::Fixed;
            }
        }
        for part in path_points.windows(3) {
            self.add_corner(part[1], [part[0], part[2]]);
        }
    }

    fn add_corner(&mut self, corner: usize, neighbors: [usize; 2]) {
        let state = &mut self.states[corner];
        let [a, b] = neighbors;
        *state = match *state {
            // The second condition: a line that comes back.
            State::New if a != b => State::Corner(neighbors),
            State::Corner(known) if known == [a, b] || known == [b, a] => State::Corner(known),
            _ => State::Fixed,
        };
    }

    /// Keeps the points that are on a side, between its ends: lines touch each other there.
    fn fix_contacts(&mut self, a: Point2<T>, b: Point2<T>) {
        let Some(window) = Aabb::from_points([a, b]) else {
            return;
        };
        for &(p, i) in self.tree.query_aabb(window) {
            if p != a && p != b && orient(a, b, p) == Orientation::Collinear {
                self.states[i] = State::Fixed;
            }
        }
    }

    /// Remembers a side, if this is not already done by one of its ends.
    fn add_side(&mut self, a: usize, b: usize) {
        if [a, b].iter().all(|i| self.states[*i] == State::Fixed) {
            self.fixed_sides.insert([a.min(b), a.max(b)]);
        }
    }

    fn candidate(&self, corner: usize, min_area: T) -> Option<Candidate<T>> {
        let State::Corner(neighbors) = self.states[corner] else {
            return None;
        };
        let [a, b] = neighbors.map(|i| self.points[i]);
        let area = triangle_area([a, self.points[corner], b]);
        // NaN and large areas never enter the list.
        (area < min_area).then_some(Candidate {
            area,
            corner,
            neighbors,
        })
    }

    fn simplify(&mut self, min_area: T) {
        let all = 0..self.points.len();
        let mut candidates: BinaryHeap<_> =
            all.filter_map(|i| self.candidate(i, min_area)).collect();
        // Corners that a point prevents from being removed, to try again after this point.
        let mut waiting = BTreeMap::<usize, Vec<usize>>::new();
        while let Some(Candidate {
            corner, neighbors, ..
        }) = candidates.pop()
        {
            let [a, b] = neighbors;
            if self.states[corner] != State::Corner(neighbors) || self.are_joined(a, b) {
                continue;
            }
            if let Some(obstacle) = self.obstacle(corner, neighbors) {
                waiting.entry(obstacle).or_default().push(corner);
                continue;
            }
            self.states[corner] = State::Removed;
            let freed = waiting.remove(&corner).unwrap_or_default();
            candidates.extend(freed.iter().filter_map(|i| self.candidate(*i, min_area)));
            self.add_side(a, b);
            for (i, new) in [(a, b), (b, a)] {
                if let State::Corner(around) = &mut self.states[i] {
                    for neighbor in around {
                        if *neighbor == corner {
                            *neighbor = new;
                        }
                    }
                    candidates.extend(self.candidate(i, min_area));
                }
            }
        }
    }

    /// Another point in the triangle of a corner, sides included.
    fn obstacle(&self, corner: usize, neighbors: [usize; 2]) -> Option<usize> {
        let [a, b] = neighbors;
        let [p, q, r] = [a, corner, b].map(|i| self.points[i]);
        let turn = orient(p, q, r);
        let is_in_triangle = |s: Point2<T>| {
            let sides = [(p, q), (q, r), (r, p)].map(|(a, b)| orient(a, b, s));
            // For a flat triangle, the window is enough.
            turn == Orientation::Collinear && sides[0] == turn
                || turn != Orientation::Collinear && !sides.contains(&turn.reversed())
        };
        let window = Aabb::from_points([p, q, r])?;
        let mut close = self.tree.query_aabb(window);
        let is_obstacle = |(s, i): &(Point2<T>, usize)| {
            let is_other = *i != a && *i != b && *i != corner;
            is_other && self.states[*i] != State::Removed && is_in_triangle(*s)
        };
        close.find(|entry| is_obstacle(entry)).map(|(_, i)| *i)
    }

    /// Whether a side already goes from a point to another one.
    fn are_joined(&self, a: usize, b: usize) -> bool {
        let is_next = |i: usize, j: usize| match self.states[i] {
            State::Corner(neighbors) => neighbors.contains(&j),
            _ => false,
        };
        is_next(a, b) || is_next(b, a) || self.fixed_sides.contains(&[a.min(b), a.max(b)])
    }

    /// Points of a path that are still there.
    fn kept(&self, path: Path<'_, T>) -> Vec<Point2<T>> {
        let is_kept = |p: &&Point2<T>| self.states[self.index(p)] != State::Removed;
        let mut points: Vec<_> = path.points().iter().filter(is_kept).copied().collect();
        if let (Path::Closed(_), Some(first)) = (path, points.first().copied())
            && points.last() != Some(&first)
        {
            points.push(first);
        }
        points
    }
}
