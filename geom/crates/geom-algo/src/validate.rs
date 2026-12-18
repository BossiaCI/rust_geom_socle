// SPDX-License-Identifier: MIT OR Apache-2.0
//! Validity of geometries, after the OGC Simple Features model.

use alloc::vec::Vec;

use geom_core::num::{ExactPredicates, Orientation, Real};
use geom_core::{
    Contains, Geometry, GeometryCollection, LineString, LinearRing, Location, MultiLineString,
    MultiPoint, MultiPolygon, Point2, Polygon, Segment,
};

use crate::SegmentIntersection;
use crate::exact::{by_position, for_each_close_pair, in_domain, is_left_of_corner};
use crate::intersection::intersect;

/// Why a geometry is not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ValidationErrorKind {
    /// A coordinate is NaN, infinite, or outside the domain of the exact predicates.
    InvalidCoordinate,
    /// A line has fewer than two different points, or a ring fewer than three.
    TooFewPoints,
    /// Rings cross or share a part of a side, or a ring does so with itself.
    SelfIntersection,
    /// A ring passes twice through a point.
    RingSelfTouch,
    /// A hole is not inside the outer ring.
    HoleOutside,
    /// A hole is inside another one.
    NestedHoles,
    /// Rings that touch cut the inside of a polygon into several parts.
    DisconnectedInterior,
    /// A polygon is inside another one of the same collection.
    NestedPolygons,
}

/// Problem found in a geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ValidationError<T> {
    /// What is wrong.
    pub kind: ValidationErrorKind,
    /// Where: a point of the geometry, or a crossing.
    pub location: Point2<T>,
}

/// Validity of geometries, after the OGC Simple Features model.
///
/// Decisions are exact. The direction of rings does not matter, as in GEOS and JTS: see
/// [`Polygon::oriented`]. Lines may cross themselves. Empty geometries are valid.
pub trait Validate<T> {
    /// All the problems found. Empty if the geometry is valid.
    ///
    /// The position of rings is only checked if they do not cross: otherwise, inside and
    /// outside have no meaning.
    #[must_use]
    fn validate(&self) -> Vec<ValidationError<T>>;

    /// Whether the geometry is valid.
    #[must_use]
    fn is_valid(&self) -> bool {
        self.validate().is_empty()
    }
}

fn check_coordinates<'a, T: ExactPredicates>(
    points: impl IntoIterator<Item = &'a Point2<T>>,
) -> Vec<ValidationError<T>> {
    let invalid = points.into_iter().filter(|p| !in_domain([*p]));
    let kind = ValidationErrorKind::InvalidCoordinate;
    invalid
        .map(|p| ValidationError { kind, location: *p })
        .collect()
}

impl<T: Real + ExactPredicates> Validate<T> for Point2<T> {
    fn validate(&self) -> Vec<ValidationError<T>> {
        check_coordinates([self])
    }
}

impl<T: Real + ExactPredicates> Validate<T> for MultiPoint<T> {
    fn validate(&self) -> Vec<ValidationError<T>> {
        check_coordinates(&self.0)
    }
}

impl<T: Real + ExactPredicates> Validate<T> for LineString<T> {
    fn validate(&self) -> Vec<ValidationError<T>> {
        let mut errors = check_coordinates(self.points());
        if let (true, [first, others @ ..]) = (errors.is_empty(), self.points())
            && others.iter().all(|p| p == first)
        {
            let kind = ValidationErrorKind::TooFewPoints;
            errors.push(ValidationError {
                kind,
                location: *first,
            });
        }
        errors
    }
}

impl<T: Real + ExactPredicates> Validate<T> for MultiLineString<T> {
    fn validate(&self) -> Vec<ValidationError<T>> {
        self.0.iter().flat_map(Validate::validate).collect()
    }
}

impl<T: Real + ExactPredicates> Validate<T> for Polygon<T> {
    fn validate(&self) -> Vec<ValidationError<T>> {
        validate_polygons(core::slice::from_ref(self))
    }
}

impl<T: Real + ExactPredicates> Validate<T> for MultiPolygon<T> {
    /// Polygons may touch each other at isolated points only.
    fn validate(&self) -> Vec<ValidationError<T>> {
        validate_polygons(&self.0)
    }
}

impl<T: Real + ExactPredicates> Validate<T> for GeometryCollection<T> {
    /// Elements are checked one by one: they may overlap.
    fn validate(&self) -> Vec<ValidationError<T>> {
        self.0.iter().flat_map(Validate::validate).collect()
    }
}

impl<T: Real + ExactPredicates> Validate<T> for Geometry<T> {
    fn validate(&self) -> Vec<ValidationError<T>> {
        match self {
            Self::Point(g) => g.validate(),
            Self::LineString(g) => g.validate(),
            Self::Polygon(g) => g.validate(),
            Self::MultiPoint(g) => g.validate(),
            Self::MultiLineString(g) => g.validate(),
            Self::MultiPolygon(g) => g.validate(),
            Self::GeometryCollection(g) => g.validate(),
            _ => Vec::new(), // `Geometry` is non-exhaustive: types added later.
        }
    }
}

struct Ring<'a, T> {
    original: &'a LinearRing<T>,
    /// Without repeated points, nor the first one at the end.
    points: Vec<Point2<T>>,
    polygon: usize,
}

impl<'a, T: Real + ExactPredicates> Ring<'a, T> {
    fn new(original: &'a LinearRing<T>, polygon: usize) -> Self {
        let mut points = original.points().to_vec();
        points.dedup();
        points.pop();
        Self {
            original,
            points,
            polygon,
        }
    }

    fn next(&self, i: usize) -> usize {
        if i + 1 == self.points.len() { 0 } else { i + 1 }
    }

    /// The ring around a point that is on it: the previous point, this one, the next one.
    fn corner(&self, p: Point2<T>) -> Option<[Point2<T>; 3]> {
        let points = &self.points;
        if let Some(i) = points.iter().position(|q| *q == p) {
            let before = if i == 0 { points.len() - 1 } else { i - 1 };
            return Some([points[before], p, points[self.next(i)]]);
        }
        (0..points.len())
            .map(|i| (points[i], points[self.next(i)]))
            .find_map(|(a, b)| {
                let touches = intersect(&Segment::new(a, b), &Segment::new(p, p));
                (touches != SegmentIntersection::Disjoint).then_some([a, p, b])
            })
    }

    /// Whether this ring is inside another one. They may touch, but not cross or overlap.
    fn is_inside(&self, other: &Self) -> bool {
        for p in &self.points {
            match other.original.locate(p) {
                Some(Location::Inside) => return true,
                Some(Location::Boundary) => {}
                Some(Location::Outside) | None => return false,
            }
        }
        // All points are on the other ring. Between them, this ring is on one side only.
        let Some([before, p, after]) = other.corner(self.points[0]) else {
            return false;
        };
        let clockwise = other.original.orientation() == Some(Orientation::Clockwise);
        let corner = if clockwise {
            [after, p, before]
        } else {
            [before, p, after]
        };
        is_left_of_corner(corner, self.points[1])
    }
}

fn validate_polygons<T: Real + ExactPredicates>(
    polygons: &[Polygon<T>],
) -> Vec<ValidationError<T>> {
    let all_rings = || polygons.iter().flat_map(Polygon::rings);
    let mut errors = check_coordinates(all_rings().flat_map(LinearRing::points));
    if !errors.is_empty() {
        return errors;
    }
    // The outer ring of each polygon comes before its holes.
    let rings: Vec<Ring<'_, T>> = polygons
        .iter()
        .enumerate()
        .flat_map(|(i, polygon)| polygon.rings().iter().map(move |ring| Ring::new(ring, i)))
        .collect();
    let mut report = |kind, location| errors.push(ValidationError { kind, location });

    for ring in &rings {
        if ring.points.len() < 3 {
            report(ValidationErrorKind::TooFewPoints, ring.original.points()[0]);
        }
    }
    let mut touches = find_touches(&rings, &mut report);
    touches.sort_unstable_by(|a, b| by_position(&a.2, &b.2).then((a.0, a.1).cmp(&(b.0, b.1))));
    touches.dedup();
    for &(a, b, p) in &touches {
        let (Some(corner), Some([before, _, after])) = (rings[a].corner(p), rings[b].corner(p))
        else {
            continue;
        };
        if is_left_of_corner(corner, before) != is_left_of_corner(corner, after) {
            report(ValidationErrorKind::SelfIntersection, p);
        }
    }
    if !errors.is_empty() {
        errors.sort_by(|a, b| by_position(&a.location, &b.location));
        errors.dedup();
        return errors;
    }
    check_positions(&rings, &mut |kind, location| {
        errors.push(ValidationError { kind, location })
    });
    check_connections(&rings, &touches, &mut |kind, location| {
        errors.push(ValidationError { kind, location });
    });
    errors
}

/// Reports crossings, and returns the points where two rings touch, with their positions.
fn find_touches<T: Real + ExactPredicates>(
    rings: &[Ring<'_, T>],
    report: &mut impl FnMut(ValidationErrorKind, Point2<T>),
) -> Vec<(usize, usize, Point2<T>)> {
    let (mut segments, mut sources) = (Vec::new(), Vec::new());
    // Rings with too few points are already reported.
    for (r, ring) in rings
        .iter()
        .enumerate()
        .filter(|(_, ring)| ring.points.len() >= 3)
    {
        for (i, p) in ring.points.iter().enumerate() {
            segments.push(Segment::new(*p, ring.points[ring.next(i)]));
            sources.push((r, i));
        }
    }
    let mut touches = Vec::new();
    for_each_close_pair(&segments, |i, j| {
        let ((r, a), (s, b)) = (sources[i], sources[j]);
        let is_next = r == s && (rings[r].next(a) == b || rings[r].next(b) == a);
        match intersect(&segments[i], &segments[j]) {
            SegmentIntersection::Disjoint => {}
            SegmentIntersection::Touching(_) if is_next => {}
            SegmentIntersection::Touching(p) if r == s => {
                report(ValidationErrorKind::RingSelfTouch, p);
            }
            SegmentIntersection::Touching(p) => touches.push((r.min(s), r.max(s), p)),
            SegmentIntersection::Crossing(p)
            | SegmentIntersection::Overlapping(Segment { start: p, .. }) => {
                report(ValidationErrorKind::SelfIntersection, p);
            }
        }
    });
    touches
}

/// Checks that holes and polygons are where they should be.
fn check_positions<T: Real + ExactPredicates>(
    rings: &[Ring<'_, T>],
    report: &mut impl FnMut(ValidationErrorKind, Point2<T>),
) {
    let polygons: Vec<&[Ring<'_, T>]> = rings.chunk_by(|a, b| a.polygon == b.polygon).collect();
    for polygon in &polygons {
        let [exterior, holes @ ..] = polygon else {
            continue;
        };
        for (i, hole) in holes.iter().enumerate() {
            if !hole.is_inside(exterior) {
                report(ValidationErrorKind::HoleOutside, hole.points[0]);
            }
            let others = holes.iter().enumerate().filter(|(j, _)| *j != i);
            if others.into_iter().any(|(_, other)| hole.is_inside(other)) {
                report(ValidationErrorKind::NestedHoles, hole.points[0]);
            }
        }
        for other in &polygons {
            let is_nested = other[0].polygon != exterior.polygon
                && exterior.is_inside(&other[0])
                && !other[1..].iter().any(|hole| exterior.is_inside(hole));
            if is_nested {
                report(ValidationErrorKind::NestedPolygons, exterior.points[0]);
            }
        }
    }
}

/// Checks that the inside of each polygon is in one piece.
///
/// It is cut where a chain of rings that touch closes on itself. In the graph that links each
/// ring to the points where it touches others, this is a cycle.
fn check_connections<T: Real + ExactPredicates>(
    rings: &[Ring<'_, T>],
    touches: &[(usize, usize, Point2<T>)],
    report: &mut impl FnMut(ValidationErrorKind, Point2<T>),
) {
    // Disjoint sets of rings already linked.
    let mut parents: Vec<usize> = (0..rings.len()).collect();
    let root = |parents: &[usize], mut i: usize| {
        while parents[i] != i {
            i = parents[i];
        }
        i
    };
    let mut inner: Vec<_> = touches
        .iter()
        .filter(|(a, b, _)| rings[*a].polygon == rings[*b].polygon)
        .collect();
    inner.sort_by(|a, b| by_position(&a.2, &b.2).then(rings[a.0].polygon.cmp(&rings[b.0].polygon)));
    for group in inner.chunk_by(|a, b| a.2 == b.2 && rings[a.0].polygon == rings[b.0].polygon) {
        let mut members: Vec<usize> = group.iter().flat_map(|(a, b, _)| [*a, *b]).collect();
        members.sort_unstable();
        members.dedup();
        for &member in &members[1..] {
            let (a, b) = (root(&parents, members[0]), root(&parents, member));
            if a == b {
                report(ValidationErrorKind::DisconnectedInterior, group[0].2);
                break;
            }
            parents[b] = a;
        }
    }
}
