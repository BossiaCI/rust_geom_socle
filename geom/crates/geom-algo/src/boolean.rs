// SPDX-License-Identifier: MIT OR Apache-2.0
//! Boolean operations on polygons (ADR-007).
//!
//! The method of Martínez, Rueda and Feito (2013), in three separate steps:
//!
//! 1. outlines are divided where they meet, so that rounding cannot change the next steps;
//! 2. a line sweeps the edges from left to right, and tells which polygons are on each side of
//!    them;
//! 3. edges with the result on one side only are linked into rings, in a planar graph.

use alloc::collections::BTreeSet;
use alloc::vec::Vec;
use core::cmp::Ordering;
use core::slice;

use geom_core::num::{ExactPredicates, Orientation, Real};
use geom_core::{LinearRing, MultiPolygon, Point2, Polygon, Segment};
use geom_topo::{HalfEdge, PlanarGraph};

use crate::exact::{by_position, orient};
use crate::{Error, PrecisionModel, split_at_intersections};

/// Operation on two surfaces, A and B.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BooleanOp {
    /// In A or in B.
    Union,
    /// In A and in B.
    Intersection,
    /// In A but not in B.
    Difference,
    /// In A or in B, but not in both.
    SymmetricDifference,
}

impl BooleanOp {
    fn contains(self, [a, b]: [bool; 2]) -> bool {
        match self {
            Self::Union => a || b,
            Self::Intersection => a && b,
            Self::Difference => a && !b,
            Self::SymmetricDifference => a != b,
        }
    }
}

/// Boolean operations on [`Polygon`] and [`MultiPolygon`], mixed at will.
///
/// Polygons must be [valid](crate::Validate). Those of a `MultiPolygon` may also overlap: it
/// then stands for their union.
///
/// The result is a valid `MultiPolygon`, with outer rings counterclockwise and holes clockwise.
/// Where surfaces only share points or lines, nothing is returned. Points where outlines meet
/// stay in the result, even in the middle of a straight side.
///
/// # Errors
///
/// Those of [`split_at_intersections`], mostly [`Error::OutsideDomain`] if a coordinate is NaN
/// or too large.
///
/// ```
/// use geom_algo::BooleanOps;
/// use geom_core::{Aabb, Area, Point, Polygon};
///
/// let square = |x, y| {
///     Polygon::from(Aabb::from_corners(Point::new([x, y]), Point::new([x + 2.0, y + 2.0])))
/// };
/// let (a, b) = (square(0.0, 0.0), square(1.0, 1.0));
/// assert_eq!(a.union(&b)?.area(), 7.0);
/// assert_eq!(a.intersection(&b)?.area(), 1.0);
/// assert_eq!(a.difference(&b)?.area(), 3.0);
/// assert_eq!(a.symmetric_difference(&b)?.0.len(), 2);
/// # Ok::<(), geom_algo::Error>(())
/// ```
pub trait BooleanOps<T: Real + ExactPredicates> {
    /// The polygons that make up the surface.
    fn polygons(&self) -> &[Polygon<T>];

    /// Result of an operation, with a choice of precision.
    ///
    /// # Errors
    ///
    /// See [`BooleanOps`].
    fn boolean(
        &self,
        other: &impl BooleanOps<T>,
        operation: BooleanOp,
        precision: PrecisionModel<T>,
    ) -> Result<MultiPolygon<T>, Error> {
        overlay([self.polygons(), other.polygons()], operation, precision)
    }

    /// Surface in at least one of the two.
    ///
    /// # Errors
    ///
    /// See [`BooleanOps`].
    fn union(&self, other: &impl BooleanOps<T>) -> Result<MultiPolygon<T>, Error> {
        self.boolean(other, BooleanOp::Union, PrecisionModel::Floating)
    }

    /// Surface in both.
    ///
    /// # Errors
    ///
    /// See [`BooleanOps`].
    fn intersection(&self, other: &impl BooleanOps<T>) -> Result<MultiPolygon<T>, Error> {
        self.boolean(other, BooleanOp::Intersection, PrecisionModel::Floating)
    }

    /// Surface in this one but not in the other.
    ///
    /// # Errors
    ///
    /// See [`BooleanOps`].
    fn difference(&self, other: &impl BooleanOps<T>) -> Result<MultiPolygon<T>, Error> {
        self.boolean(other, BooleanOp::Difference, PrecisionModel::Floating)
    }

    /// Surface in one of the two only.
    ///
    /// # Errors
    ///
    /// See [`BooleanOps`].
    fn symmetric_difference(&self, other: &impl BooleanOps<T>) -> Result<MultiPolygon<T>, Error> {
        self.boolean(
            other,
            BooleanOp::SymmetricDifference,
            PrecisionModel::Floating,
        )
    }
}

impl<T: Real + ExactPredicates> BooleanOps<T> for Polygon<T> {
    fn polygons(&self) -> &[Self] {
        slice::from_ref(self)
    }
}

impl<T: Real + ExactPredicates> BooleanOps<T> for MultiPolygon<T> {
    fn polygons(&self) -> &[Polygon<T>] {
        &self.0
    }
}

/// Union of any number of polygons at once: much faster than adding them one by one.
///
/// # Errors
///
/// See [`BooleanOps`].
///
/// ```
/// use geom_algo::{PrecisionModel, union_all};
/// use geom_core::{Aabb, Area, Point, Polygon};
///
/// let bar = |x: f64| {
///     Polygon::from(Aabb::from_corners(Point::new([x, 0.0]), Point::new([x + 2.0, 1.0])))
/// };
/// let bars = [bar(0.0), bar(1.0), bar(2.0), bar(9.0)];
/// let union = union_all(&bars, PrecisionModel::Floating)?;
/// assert_eq!((union.0.len(), union.area()), (2, 6.0));
/// # Ok::<(), geom_algo::Error>(())
/// ```
pub fn union_all<T: Real + ExactPredicates>(
    polygons: &[Polygon<T>],
    precision: PrecisionModel<T>,
) -> Result<MultiPolygon<T>, Error> {
    overlay([polygons, &[]], BooleanOp::Union, precision)
}

fn overlay<T: Real + ExactPredicates>(
    surfaces: [&[Polygon<T>]; 2],
    operation: BooleanOp,
    precision: PrecisionModel<T>,
) -> Result<MultiPolygon<T>, Error> {
    let (mut segments, mut surface_of) = (Vec::new(), Vec::new());
    for (surface, polygons) in surfaces.into_iter().enumerate() {
        for polygon in polygons {
            // The inside is on the left of every segment.
            for ring in polygon.clone().oriented().rings() {
                segments.extend(ring.segments());
            }
        }
        surface_of.resize(segments.len(), surface);
    }
    overlay_segments(&segments, |i| surface_of[i], operation, precision)
}

/// Surface that closed outlines surround, where they turn more often counterclockwise than
/// clockwise.
pub(crate) fn surface_inside<T: Real + ExactPredicates>(
    segments: &[Segment<T>],
) -> Result<MultiPolygon<T>, Error> {
    overlay_segments(segments, |_| 0, BooleanOp::Union, PrecisionModel::Floating)
}

fn overlay_segments<T: Real + ExactPredicates>(
    segments: &[Segment<T>],
    surface_of: impl Fn(usize) -> usize,
    operation: BooleanOp,
    precision: PrecisionModel<T>,
) -> Result<MultiPolygon<T>, Error> {
    let parts = split_at_intersections(segments, precision)?;
    let parts = parts.iter().map(|p| (p.segment, surface_of(p.source)));
    let mut edges = merge(parts);
    sweep(&mut edges, operation);
    link(&edges)
}

// --- Edges --------------------------------------------------------------------------------

/// Part of the outlines, from left to right, or upwards if it is vertical. What is on its left
/// is thus above.
struct Edge<T> {
    segment: Segment<T>,
    /// For each surface, how many more times it covers the points above than those below.
    change: [i32; 2],
    /// For each surface, how many times it covers the points above.
    above: [i32; 2],
    /// Whether the points below and above are in the result.
    is_in_result: [bool; 2],
    /// Closest edge below with the result on one side only, when the sweep line arrives.
    below: Option<usize>,
}

impl<T> Edge<T> {
    fn is_limit(&self) -> bool {
        self.is_in_result[0] != self.is_in_result[1]
    }
}

/// Order of edges as the sweep line meets them: by start, then from bottom to top.
fn by_start<T: Real + ExactPredicates>(s: &Segment<T>, t: &Segment<T>) -> Ordering {
    by_position(&s.start, &t.start).then_with(|| upwards(orient(s.start, s.end, t.end)))
}

/// Order of an edge and another one, from the side of the second.
fn upwards(side: Orientation) -> Ordering {
    match side {
        Orientation::CounterClockwise => Ordering::Less,
        Orientation::Clockwise => Ordering::Greater,
        Orientation::Collinear => Ordering::Equal,
    }
}

/// Edges in the order of [`by_start`], each of them once.
fn merge<T: Real + ExactPredicates>(
    parts: impl Iterator<Item = (Segment<T>, usize)>,
) -> Vec<Edge<T>> {
    let edge = |(s, surface): (Segment<T>, usize)| {
        let is_forward = by_position(&s.start, &s.end).is_lt();
        let mut change = [0; 2];
        change[surface] = if is_forward { 1 } else { -1 };
        Edge {
            segment: if is_forward {
                s
            } else {
                Segment::new(s.end, s.start)
            },
            change,
            above: [0; 2],
            is_in_result: [false; 2],
            below: None,
        }
    };
    let mut edges: Vec<_> = parts.map(edge).collect();
    edges.sort_unstable_by(|a, b| by_start(&a.segment, &b.segment));
    edges.dedup_by(|edge, kept| {
        // Parts in the same direction from the same point have the same end.
        let is_same = edge.segment == kept.segment;
        if is_same {
            for i in 0..2 {
                kept.change[i] += edge.change[i];
            }
        }
        is_same
    });
    // Those between two polygons of the same surface have no effect: only to be faster.
    edges.retain(|edge| edge.change != [0; 2]);
    edges
}

// --- Sweep --------------------------------------------------------------------------------

/// Edge under the sweep line. From bottom to top: as edges do not cross, this order does not
/// change as long as they are there.
struct Active<T> {
    segment: Segment<T>,
    index: usize,
}

impl<T: Real + ExactPredicates> Ord for Active<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        let (s, t) = (&self.segment, &other.segment);
        let order = match by_position(&s.start, &t.start) {
            Ordering::Less => upwards(orient(s.start, s.end, t.start)),
            // The edges are already sorted from bottom to top.
            Ordering::Equal => Ordering::Equal,
            Ordering::Greater => upwards(orient(t.start, t.end, s.start)).reverse(),
        };
        order.then_with(|| self.index.cmp(&other.index))
    }
}

impl<T: Real + ExactPredicates> PartialOrd for Active<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: Real + ExactPredicates> PartialEq for Active<T> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl<T: Real + ExactPredicates> Eq for Active<T> {}

/// Finds what is on both sides of each edge, from the closest edge below.
fn sweep<T: Real + ExactPredicates>(edges: &mut [Edge<T>], operation: BooleanOp) {
    let mut by_end: Vec<usize> = (0..edges.len()).collect();
    by_end.sort_unstable_by(|a, b| by_position(&edges[*a].segment.end, &edges[*b].segment.end));
    let mut ends = by_end.into_iter().peekable();
    let mut active = BTreeSet::new();
    for index in 0..edges.len() {
        let segment = edges[index].segment;
        let is_over = |i: &usize| by_position(&edges[*i].segment.end, &segment.start).is_le();
        while let Some(index) = ends.next_if(is_over) {
            let segment = edges[index].segment;
            active.remove(&Active { segment, index });
        }
        let new = Active { segment, index };
        let previous = active.range(..&new).next_back();
        let previous: Option<usize> = previous.map(|edge: &Active<T>| edge.index);
        let covers = previous.map_or([0; 2], |i| edges[i].above);
        let below = previous.and_then(|i| {
            if edges[i].is_limit() {
                Some(i)
            } else {
                edges[i].below
            }
        });
        active.insert(new);
        let edge = &mut edges[index];
        edge.below = below;
        edge.above = [0, 1].map(|i| covers[i] + edge.change[i]);
        edge.is_in_result =
            [covers, edge.above].map(|count| operation.contains(count.map(|n| n > 0)));
    }
}

// --- Rings --------------------------------------------------------------------------------

/// Links the edges that limit the result.
fn link<T: Real + ExactPredicates>(edges: &[Edge<T>]) -> Result<MultiPolygon<T>, Error> {
    // Rank in the graph of each edge of the result.
    let mut ranks = alloc::vec![0; edges.len()];
    let mut limits = Vec::new();
    for (i, edge) in edges.iter().enumerate().filter(|(_, e)| e.is_limit()) {
        ranks[i] = limits.len();
        limits.push(edge);
    }
    let sides = |edge: &&Edge<T>| {
        let [below, above] = edge.is_in_result;
        (edge.segment, [above, below])
    };
    let graph = PlanarGraph::new(limits.iter().map(sides)).map_err(|_| Error::OutsideDomain)?;
    // The upper side of the edge of rank i is at 2 i, the lower one at 2 i + 1.
    let position = |h: HalfEdge| 2 * h.edge() + usize::from(!h.is_forward());

    // A surface in one piece has an outline around it, and one around each group of holes.
    let mut outlines = alloc::vec![usize::MAX; 2 * limits.len()];
    let mut polygon_of: Vec<Option<usize>> = Vec::new();
    let mut polygons: Vec<(LinearRing<T>, Vec<LinearRing<T>>)> = Vec::new();
    let mut waiting: Vec<Vec<LinearRing<T>>> = Vec::new();
    let mut places = alloc::vec![None; graph.points().len()];
    for first in graph.half_edges() {
        if !graph.left(first) || outlines[position(first)] != usize::MAX {
            continue;
        }
        let outline: Vec<_> = graph.outline(first).collect();
        for h in &outline {
            outlines[position(*h)] = polygon_of.len();
        }
        let (mut exterior, mut holes) = (None, Vec::new());
        for ring in simple_rings(&graph, &outline, &mut places) {
            match ring.orientation() {
                Some(Orientation::CounterClockwise) => exterior = Some(ring),
                _ => holes.push(ring),
            }
        }
        if let Some(exterior) = exterior {
            polygon_of.push(Some(polygons.len()));
            polygons.push((exterior, holes));
            waiting.push(Vec::new());
        } else {
            polygon_of.push(None);
            waiting.push(holes);
        }
    }

    // The sweep line meets a group of holes by its leftmost point, where the surface is below.
    // The closest edge below is another limit of the same surface, met before.
    for (rank, edge) in limits.iter().enumerate() {
        let [is_below, _] = edge.is_in_result;
        let Some(below) = edge.below.filter(|_| is_below) else {
            continue;
        };
        let outline = outlines[2 * rank + 1];
        if polygon_of[outline].is_none() {
            let around = outlines[2 * ranks[below]];
            polygon_of[outline] = polygon_of.get(around).copied().flatten();
            if let Some(polygon) = polygon_of[outline] {
                polygons[polygon].1.append(&mut waiting[outline]);
            }
        }
    }
    let polygon = |(exterior, holes)| Polygon::new(exterior, holes);
    Ok(MultiPolygon(polygons.into_iter().map(polygon).collect()))
}

/// Divides an outline that passes several times through a point.
fn simple_rings<T: Real + ExactPredicates>(
    graph: &PlanarGraph<T, bool>,
    outline: &[HalfEdge],
    places: &mut [Option<usize>],
) -> Vec<LinearRing<T>> {
    let mut rings = Vec::new();
    let mut close = |path: &[usize]| {
        let points: Vec<Point2<T>> = path.iter().map(|i| graph.points()[*i]).collect();
        rings.extend(LinearRing::from_open(points));
    };
    let mut path: Vec<usize> = Vec::new();
    for h in outline {
        let point = graph.start_index(*h);
        if let Some(place) = places[point] {
            // Back to the same point: what is between is a ring.
            path[place..].iter().for_each(|i| places[*i] = None);
            close(&path.split_off(place));
        }
        places[point] = Some(path.len());
        path.push(point);
    }
    path.iter().for_each(|i| places[*i] = None);
    close(&path);
    rings
}
