// SPDX-License-Identifier: MIT OR Apache-2.0
//! Planar graph in 2D.

use alloc::vec::Vec;
use core::cmp::Ordering;
use core::iter;

use geom_core::num::{ExactPredicates, Orientation, Predicate};
use geom_core::{Point2, Segment};

use crate::Error;

/// One direction of an edge of a [`PlanarGraph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HalfEdge(usize);

impl HalfEdge {
    /// The same edge in the other direction.
    #[must_use]
    pub fn reversed(self) -> Self {
        Self(self.0 ^ 1)
    }

    /// Position of the edge in the list given to [`PlanarGraph::new`].
    #[must_use]
    pub fn edge(self) -> usize {
        self.0 / 2
    }

    /// Whether the direction is the one given to [`PlanarGraph::new`].
    #[must_use]
    pub fn is_forward(self) -> bool {
        self.0.is_multiple_of(2)
    }
}

/// Points linked by segments that only meet at their ends, with a value on each side of every
/// segment.
///
/// The edges around each point are sorted with exact predicates. Following them gives the
/// outline of the faces.
///
/// ```
/// use geom_core::{Point, Segment};
/// use geom_topo::PlanarGraph;
///
/// // A square cut by a diagonal.
/// let [a, b, c, d] = [[0, 0], [1, 0], [1, 1], [0, 1]].map(Point::new);
/// let sides = [(a, b), (b, c), (c, d), (d, a), (a, c)];
/// let edges = sides.map(|(a, b)| (Segment::new(a, b), ["left", "right"]));
/// let graph = PlanarGraph::new(edges)?;
///
/// assert_eq!(graph.points().len(), 4);
/// let first = graph.half_edges().next().unwrap();
/// assert_eq!(*graph.left(first), "left");
/// let corners: Vec<_> = graph.outline(first).map(|h| graph.start(h)).collect();
/// assert_eq!(corners, [a, b, c]);
/// # Ok::<(), geom_topo::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct PlanarGraph<T, S> {
    /// Sorted by x, then y.
    points: Vec<Point2<T>>,
    /// For each half-edge, the point where it starts.
    starts: Vec<usize>,
    /// For each half-edge, the value on its left.
    sides: Vec<S>,
    /// Half-edges by point, counterclockwise around each of them.
    around: Vec<HalfEdge>,
    /// For each point, where its half-edges begin in `around`. One more at the end.
    offsets: Vec<usize>,
    /// For each half-edge, its place in `around`.
    places: Vec<usize>,
}

impl<T: ExactPredicates, S> PlanarGraph<T, S> {
    /// Graph of these edges, with the values on their left and on their right. In O(n log n).
    ///
    /// Edges that cross, or that touch elsewhere than at their ends, give a graph without
    /// meaning: this is not checked.
    ///
    /// # Errors
    ///
    /// - [`Error::OutsideDomain`] if a coordinate is NaN or outside the domain of
    ///   [`orient2d`](geom_core::num::orient2d).
    /// - [`Error::EmptyEdge`] if an edge starts and ends at the same point.
    /// - [`Error::OverlappingEdges`] if two edges leave a point in the same direction.
    pub fn new(edges: impl IntoIterator<Item = (Segment<T>, [S; 2])>) -> Result<Self, Error> {
        let (mut ends, mut sides) = (Vec::new(), Vec::new());
        for (segment, values) in edges {
            let is_supported = |x: &T| x.is_in_domain(Predicate::Orient2d);
            let both = [segment.start, segment.end];
            if !both.iter().all(|p| p.as_array().iter().all(is_supported)) {
                return Err(Error::OutsideDomain);
            }
            if segment.start == segment.end {
                return Err(Error::EmptyEdge);
            }
            ends.extend(both);
            sides.extend(values);
        }

        let mut order: Vec<usize> = (0..ends.len()).collect();
        order.sort_unstable_by(|a, b| by_position(&ends[*a], &ends[*b]));
        let mut points = Vec::new();
        let mut starts = alloc::vec![0; ends.len()];
        let (mut around, mut offsets) = (Vec::with_capacity(ends.len()), alloc::vec![0]);
        for group in order.chunk_by(|a, b| ends[*a] == ends[*b]) {
            let center = ends[group[0]];
            group.iter().for_each(|h| starts[*h] = points.len());
            points.push(center);
            let first = around.len();
            around.extend(group.iter().copied().map(HalfEdge));
            let end = |h: &HalfEdge| ends[h.reversed().0];
            let compare = |a: &HalfEdge, b: &HalfEdge| by_angle(center, end(a), end(b));
            around[first..].sort_unstable_by(compare);
            let mut pairs = around[first..].windows(2);
            if pairs.any(|pair| compare(&pair[0], &pair[1]).is_eq()) {
                return Err(Error::OverlappingEdges);
            }
            offsets.push(around.len());
        }
        let mut places = alloc::vec![0; around.len()];
        for (place, half_edge) in around.iter().enumerate() {
            places[half_edge.0] = place;
        }
        Ok(Self {
            points,
            starts,
            sides,
            around,
            offsets,
            places,
        })
    }
}

impl<T: Copy, S> PlanarGraph<T, S> {
    /// Points of the graph, sorted by x, then y.
    #[must_use]
    pub fn points(&self) -> &[Point2<T>] {
        &self.points
    }

    /// Both directions of every edge, in the order given to [`new`](Self::new).
    pub fn half_edges(&self) -> impl ExactSizeIterator<Item = HalfEdge> + use<T, S> {
        (0..self.starts.len()).map(HalfEdge)
    }

    /// Half-edges that start at the point of this rank in [`points`](Self::points),
    /// counterclockwise. Empty if there is no such point.
    #[must_use]
    pub fn edges_from(&self, point: usize) -> &[HalfEdge] {
        match self.offsets.get(point..).unwrap_or_default() {
            [from, to, ..] => &self.around[*from..*to],
            _ => &[],
        }
    }

    /// Rank in [`points`](Self::points) of the point where a half-edge starts.
    ///
    /// Like the other methods that take a half-edge, panics if it comes from a larger graph.
    #[must_use]
    pub fn start_index(&self, h: HalfEdge) -> usize {
        self.starts[h.0]
    }

    /// Point where a half-edge starts.
    #[must_use]
    pub fn start(&self, h: HalfEdge) -> Point2<T> {
        self.points[self.starts[h.0]]
    }

    /// Point where a half-edge ends.
    #[must_use]
    pub fn end(&self, h: HalfEdge) -> Point2<T> {
        self.start(h.reversed())
    }

    /// Value on the left of a half-edge. The one on its right is on the left of the
    /// [reversed](HalfEdge::reversed) one.
    #[must_use]
    pub fn left(&self, h: HalfEdge) -> &S {
        &self.sides[h.0]
    }

    /// Value on the left of a half-edge, to change it.
    #[must_use]
    pub fn left_mut(&mut self, h: HalfEdge) -> &mut S {
        &mut self.sides[h.0]
    }

    /// Following half-edge along the face on the left.
    #[must_use]
    pub fn next(&self, h: HalfEdge) -> HalfEdge {
        // At the end, the first edge clockwise from the one we come from.
        let back = h.reversed();
        let point = self.starts[back.0];
        let (first, last) = (self.offsets[point], self.offsets[point + 1] - 1);
        let place = self.places[back.0];
        self.around[if place == first { last } else { place - 1 }]
    }

    /// Closed path along the face on the left, from this half-edge.
    ///
    /// Counterclockwise around a face, clockwise along a hole or the outside. A face with
    /// holes has several of them.
    pub fn outline(&self, h: HalfEdge) -> impl Iterator<Item = HalfEdge> + '_ {
        let following = move |current: &HalfEdge| Some(self.next(*current)).filter(|n| *n != h);
        iter::successors(Some(h), following)
    }
}

fn by_position<T: PartialOrd>(a: &Point2<T>, b: &Point2<T>) -> Ordering {
    let order = a.as_array().partial_cmp(b.as_array());
    order.unwrap_or(Ordering::Equal)
}

/// Order of two points by direction from a center, counterclockwise from the positive x axis.
fn by_angle<T: ExactPredicates>(center: Point2<T>, a: Point2<T>, b: Point2<T>) -> Ordering {
    let is_in_second_half =
        |p: Point2<T>| p.y() < center.y() || (p.y() == center.y() && p.x() < center.x());
    is_in_second_half(a)
        .cmp(&is_in_second_half(b))
        .then_with(
            || match T::orient2d_unchecked(center.to_array(), a.to_array(), b.to_array()) {
                Orientation::CounterClockwise => Ordering::Less,
                Orientation::Clockwise => Ordering::Greater,
                Orientation::Collinear => Ordering::Equal,
            },
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom_core::Point;

    fn graph(edges: &[[[f64; 2]; 2]]) -> Result<PlanarGraph<f64, usize>, Error> {
        let edge = |(i, [a, b]): (usize, &[[f64; 2]; 2])| {
            let segment = Segment::new(Point::new(*a), Point::new(*b));
            (segment, [2 * i, 2 * i + 1])
        };
        PlanarGraph::new(edges.iter().enumerate().map(edge))
    }

    #[test]
    fn faces_with_holes_and_dead_ends() {
        let [a, b, c, d] = [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]];
        let inner = [[1.0, 1.0], [2.0, 1.0], [1.0, 2.0]];
        let g = graph(&[
            [a, b],
            [c, b], // Against the direction of the outline.
            [c, d],
            [d, a],
            [a, [0.5, 0.5]],
            [inner[0], inner[1]],
            [inner[1], inner[2]],
            [inner[2], inner[0]],
        ])
        .unwrap();
        assert_eq!(g.points().len(), 8);
        assert!(g.edges_from(8).is_empty() && g.edges_from(usize::MAX).is_empty());
        let outline = |i: usize, is_forward: bool| -> Vec<_> {
            let h = HalfEdge(2 * i + usize::from(!is_forward));
            assert_eq!((h.edge(), h.is_forward()), (i, is_forward));
            g.outline(h).map(|h| g.start(h).to_array()).collect()
        };
        // Inside the square, the dead end is followed both ways.
        assert_eq!(outline(0, true), [a, b, c, d, a, [0.5, 0.5]]);
        assert_eq!(outline(0, false), [b, a, d, c]);
        assert_eq!(outline(5, true), inner);
        assert_eq!(outline(5, false), [inner[1], inner[0], inner[2]]);
        assert_eq!(g.edges_from(0).len(), 3);
        assert_eq!(g.edges_from(8), []);
        for (i, h) in g.half_edges().enumerate() {
            assert_eq!(*g.left(h), i);
            assert_eq!(g.end(h), g.start(g.next(h)));
            assert!(g.edges_from(g.start_index(h)).contains(&h));
        }
    }

    #[test]
    fn edges_are_sorted_exactly() {
        // Directions too close for rounded angles.
        let far = [
            [1e15, 1.0],
            [1e15, 2.0],
            [1e15 + 1.0, 1.0],
            [-1e15, 1.0],
            [0.0, -1.0],
        ];
        let g = graph(&far.map(|p| [[0.0, 0.0], p])).unwrap();
        let center = g.points().iter().position(|p| *p == Point::new([0.0, 0.0]));
        let order: Vec<_> = g
            .edges_from(center.unwrap())
            .iter()
            .map(|h| h.edge())
            .collect();
        assert_eq!(order, [2, 0, 1, 3, 4]);
    }

    #[test]
    fn wrong_edges_are_refused() {
        let (a, b, c) = ([0.0, 0.0], [1.0, 1.0], [3.0, 3.0]);
        assert_eq!(graph(&[[a, a]]).unwrap_err(), Error::EmptyEdge);
        for edges in [[[a, b], [a, c]], [[a, b], [b, a]], [[a, b], [a, b]]] {
            assert_eq!(graph(&edges).unwrap_err(), Error::OverlappingEdges);
        }
        for x in [f64::NAN, f64::INFINITY, 1e300] {
            assert_eq!(graph(&[[a, [x, 0.0]]]).unwrap_err(), Error::OutsideDomain);
        }
        assert!(graph(&[]).unwrap().points().is_empty());
    }
}
