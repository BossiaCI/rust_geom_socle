// SPDX-License-Identifier: MIT OR Apache-2.0
//! Intersections of many segments, compared with an exact reference, and planar graphs.
#![allow(clippy::float_cmp, clippy::std_instead_of_alloc, clippy::unwrap_used)] // Test code.

use std::collections::{BTreeSet, HashSet};

use geom_algo::{
    Error, PrecisionModel, SegmentIntersection, SegmentPart, segment_intersection,
    segment_intersections, split_at_intersections,
};
use geom_core::{ClosestPoint, Point, Point2, Segment};
use geom_testkit::point;
use geom_topo::PlanarGraph;
use proptest::collection::vec;
use proptest::prelude::*;

type Ends = [[i32; 2]; 2];

fn to_segment([a, b]: Ends) -> Segment<f64> {
    Segment::new(Point::new(a.map(f64::from)), Point::new(b.map(f64::from)))
}

fn small(size: i32) -> impl Strategy<Value = Vec<Ends>> {
    let p = move || [0..size, 0..size];
    vec([p(), p()], 0..25)
}

/// Segments of all kinds, short enough to be checked pair by pair.
fn segments() -> impl Strategy<Value = Vec<Segment<f64>>> {
    let any = || (point(10.0), point(10.0));
    let to_segments = |list: Vec<(Point2<f64>, Point2<f64>)>| -> Vec<_> {
        list.into_iter().map(|(a, b)| Segment::new(a, b)).collect()
    };
    // Through points very close to each other, or nearly on one line.
    let bundle = (point(10.0), vec((point(10.0), point(1e-14)), 2..20)).prop_map(|(c, list)| {
        let through = |(p, shift): (Point2<f64>, Point2<f64>)| {
            let c = c + shift.to_vector();
            Segment::new(p, c + (c - p))
        };
        list.into_iter().map(through).collect()
    });
    let nearly_aligned = (any(), vec((0.0..1.0, 0.0..1.0, point(1e-14)), 2..20));
    let nearly_aligned = nearly_aligned.prop_map(|((a, b), list)| {
        let part = |(s, t, shift): (f64, f64, Point2<f64>)| {
            Segment::new(a.lerp(b, s) + shift.to_vector(), a.lerp(b, t))
        };
        list.into_iter().map(part).collect()
    });
    prop_oneof![
        vec(any(), 0..30).prop_map(to_segments),
        small(8).prop_map(|list| list.into_iter().map(to_segment).collect()),
        bundle,
        nearly_aligned,
    ]
}

/// Exact common point of two segments that are not parallel, as two fractions.
fn exact_crossing([a, b]: Ends, [c, d]: Ends) -> Option<[(i64, i64); 2]> {
    let vector = |p: [i32; 2], q: [i32; 2]| [0, 1].map(|i| i64::from(q[i] - p[i]));
    let cross = |u: [i64; 2], v: [i64; 2]| u[0] * v[1] - u[1] * v[0];
    let (u, v, w) = (vector(a, b), vector(c, d), vector(a, c));
    let mut divisor = cross(u, v);
    let (mut s, mut t) = (cross(w, v), cross(w, u));
    if divisor < 0 {
        (divisor, s, t) = (-divisor, -s, -t);
    }
    let is_common = divisor != 0 && (0..=divisor).contains(&s) && (0..=divisor).contains(&t);
    is_common.then(|| {
        [0, 1].map(|i| {
            let numerator = i64::from(a[i]) * divisor + s * u[i];
            let common = gcd(numerator, divisor);
            (numerator / common, divisor / common)
        })
    })
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 {
        a.abs().max(1)
    } else {
        gcd(b, a % b)
    }
}

#[allow(clippy::cast_precision_loss)]
fn rounded(p: [(i64, i64); 2]) -> Point2<f64> {
    Point::new(p.map(|(n, d)| n as f64 / d as f64))
}

/// Checks that parts only meet at their ends, and that each source is still a whole path.
fn check_parts(
    segments: &[Segment<f64>],
    parts: &[SegmentPart<f64>],
    tolerance: f64,
) -> Result<(), TestCaseError> {
    for (i, a) in parts.iter().enumerate() {
        prop_assert!(a.segment.start != a.segment.end);
        for b in &parts[i + 1..] {
            let ends = |s: &Segment<f64>| [s.start, s.end];
            let (of_a, of_b) = (ends(&a.segment), ends(&b.segment));
            match segment_intersection(&a.segment, &b.segment).unwrap() {
                SegmentIntersection::Disjoint => {}
                SegmentIntersection::Touching(p) => {
                    prop_assert!(of_a.contains(&p) && of_b.contains(&p));
                }
                _ => prop_assert!(of_a.iter().all(|p| of_b.contains(p)), "{a:?} {b:?}"),
            }
        }
    }
    prop_assert!(parts.windows(2).all(|w| w[0].source <= w[1].source));
    for (i, s) in segments.iter().enumerate() {
        let path: Vec<_> = parts.iter().filter(|part| part.source == i).collect();
        let (Some(first), Some(last)) = (path.first(), path.last()) else {
            prop_assert!(s.start.distance(s.end) <= 2.0 * tolerance);
            continue;
        };
        prop_assert!(first.segment.start.distance(s.start) <= tolerance);
        prop_assert!(last.segment.end.distance(s.end) <= tolerance);
        prop_assert!(
            path.windows(2)
                .all(|w| w[0].segment.end == w[1].segment.start)
        );
        for part in path {
            prop_assert!(s.distance(part.segment.start).unwrap() <= tolerance);
        }
    }
    Ok(())
}

/// Checks Euler's formula: only true if the graph is planar and its edges well sorted.
fn check_graph(parts: &[SegmentPart<f64>]) -> Result<(), TestCaseError> {
    let mut seen = HashSet::new();
    let mut edges = Vec::new();
    for s in parts.iter().map(|part| part.segment) {
        let key = |p: Point2<f64>| p.to_array().map(|x| (x + 0.0).to_bits());
        let (a, b) = (key(s.start), key(s.end));
        if seen.insert((a.min(b), a.max(b))) {
            edges.push((s, [false; 2]));
        }
    }
    let count = edges.len();
    let mut graph = PlanarGraph::new(edges).unwrap();
    let mut outlines = 0;
    for h in graph.half_edges() {
        if !*graph.left(h) {
            outlines += 1;
            let path: Vec<_> = graph.outline(h).collect();
            path.into_iter().for_each(|h| *graph.left_mut(h) = true);
        }
    }
    let mut groups: Vec<usize> = (0..graph.points().len()).collect();
    fn root(groups: &[usize], mut i: usize) -> usize {
        while groups[i] != i {
            i = groups[i];
        }
        i
    }
    for h in graph.half_edges() {
        let (a, b) = (graph.start_index(h), graph.start_index(h.reversed()));
        let (a, b) = (root(&groups, a), root(&groups, b));
        groups[a] = b;
    }
    let components = (0..groups.len()).filter(|i| groups[*i] == *i).count();
    prop_assert_eq!(outlines + graph.points().len(), count + 2 * components);
    Ok(())
}

proptest! {
    #[test]
    fn intersections_are_those_of_all_pairs(segments in segments()) {
        let mut expected = Vec::new();
        for i in 0..segments.len() {
            for j in i + 1..segments.len() {
                match segment_intersection(&segments[i], &segments[j]).unwrap() {
                    SegmentIntersection::Disjoint => {}
                    common => expected.push((i, j, common)),
                }
            }
        }
        prop_assert_eq!(segment_intersections(&segments).unwrap(), expected);
    }

    #[test]
    fn intersections_are_exact(list in small(12)) {
        let segments: Vec<_> = list.iter().copied().map(to_segment).collect();
        let found = segment_intersections(&segments).unwrap();
        for i in 0..list.len() {
            for j in i + 1..list.len() {
                let Some(expected) = exact_crossing(list[i], list[j]) else { continue };
                let common = found.iter().find(|(a, b, _)| (*a, *b) == (i, j));
                let is_end = [list[i], list[j]].concat().iter().any(|p| {
                    expected == p.map(|x| (i64::from(x), 1))
                });
                match common.unwrap().2 {
                    SegmentIntersection::Touching(p) => {
                        prop_assert!(is_end);
                        prop_assert_eq!(p, rounded(expected));
                    }
                    SegmentIntersection::Crossing(p) => {
                        prop_assert!(!is_end);
                        prop_assert!(p.distance(rounded(expected)) < 1e-14);
                    }
                    other => prop_assert!(false, "{:?}", other),
                }
            }
        }
    }

    #[test]
    fn parts_do_not_cross(segments in segments()) {
        let parts = split_at_intersections(&segments, PrecisionModel::Floating).unwrap();
        check_parts(&segments, &parts, 1e-12)?;
        check_graph(&parts)?;
        // Nothing left to do.
        let again: Vec<_> = parts.iter().map(|part| part.segment).collect();
        let same = split_at_intersections(&again, PrecisionModel::Floating).unwrap();
        prop_assert_eq!(same.iter().map(|part| part.segment).collect::<Vec<_>>(), again);
    }

    #[test]
    fn parts_end_at_the_exact_crossings(list in small(8)) {
        let segments: Vec<_> = list.iter().copied().map(to_segment).collect();
        let parts = split_at_intersections(&segments, PrecisionModel::Floating).unwrap();
        let mut expected = BTreeSet::new();
        for (i, a) in list.iter().enumerate().filter(|(_, [a, b])| a != b) {
            expected.extend(a.map(|p| p.map(|x| (i64::from(x), 1))));
            expected.extend(list[..i].iter().filter_map(|b| exact_crossing(*a, *b)));
        }
        let expected: Vec<_> = expected.into_iter().map(rounded).collect();
        let found: Vec<_> = parts.iter().flat_map(|p| [p.segment.start, p.segment.end]).collect();
        let is_near = |list: &[Point2<f64>], p: &Point2<f64>| list.iter().any(|q| (*p).distance(*q) < 1e-13);
        prop_assert!(expected.iter().all(|p| is_near(&found, p)));
        prop_assert!(found.iter().all(|p| is_near(&expected, p)));
    }

    #[test]
    fn parts_on_a_grid(segments in segments(), scale in prop_oneof![Just(1.0), Just(0.3), Just(7.0), Just(1000.0)]) {
        let parts = split_at_intersections(&segments, PrecisionModel::Fixed { scale }).unwrap();
        let step = 1.0 / scale;
        check_parts(&segments, &parts, 4.0 * step)?;
        check_graph(&parts)?;
        for part in &parts {
            for x in part.segment.start.to_array() {
                prop_assert!((x * scale - (x * scale).round()).abs() < 1e-9);
            }
            for p in parts.iter().map(|other| other.segment.start) {
                let distance = part.segment.distance(p).unwrap();
                prop_assert!(
                    p == part.segment.start || p == part.segment.end || distance > 0.499 * step
                );
            }
        }
    }
}

#[test]
fn inputs_that_are_refused() {
    let far = Segment::new(Point::new([0.0, 0.0]), Point::new([2.0_f64.powi(50), 1.0]));
    let split = |s, scale| split_at_intersections(&[s], PrecisionModel::Fixed { scale });
    assert!(split(far, 0.25).is_ok());
    assert_eq!(split(far, 1.0), Err(Error::OutsideDomain));
    for scale in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e300, 1e-300] {
        assert_eq!(split(far, scale), Err(Error::InvalidScale));
    }
    let nan = Segment::new(Point::new([0.0, f64::NAN]), Point::new([1.0, 1.0]));
    assert_eq!(
        split_at_intersections(&[nan], PrecisionModel::Floating),
        Err(Error::OutsideDomain)
    );
    assert_eq!(segment_intersections(&[nan]), None);
}

/// New points stay in the domain of the predicates, or an error says that they cannot.
#[test]
fn parts_at_the_limits_of_the_domain() {
    let (l, u) = (2.0_f64.powi(-485), 2.0_f64.powi(-537));
    let segment = |a, b| Segment::new(Point::new(a), Point::new(b));
    let cross = [
        segment([-l, -l], [l, l]),
        segment([-l, l], [l + 4.0 * u, -l]),
    ];
    let parts = split_at_intersections(&cross, PrecisionModel::Floating).unwrap();
    assert_eq!(parts.len(), 4);
    assert_eq!(parts[0].segment.end, Point::new([0.0, 0.0]));

    let long = Segment::new(Point::new([0.0, 0.0]), Point::new([f32::MAX, 0.0]));
    let scale = f32::from_bits(0x0038_0000);
    assert_eq!(
        split_at_intersections(&[long], PrecisionModel::Fixed { scale }),
        Err(Error::OutsideDomain)
    );
}
