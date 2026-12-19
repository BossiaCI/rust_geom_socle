// SPDX-License-Identifier: MIT OR Apache-2.0
//! Known results and degenerate inputs. Properties are tested in `geom-testkit`.
#![cfg(feature = "std")]
#![allow(clippy::float_cmp, clippy::std_instead_of_core, clippy::unwrap_used)] // Test code.

use geom_algo::{
    BooleanOp, BooleanOps, ClipByRect, Error, PrecisionModel, SegmentIntersection, SidePoints,
    Simplify, Validate, ValidationErrorKind, convex_hull, frechet_distance, hausdorff_distance,
    segment_intersection, split_at_intersections, triangulate, union_all,
};
use geom_core::{
    Aabb, Area, Contains, Geometry, GeometryCollection, IndexedMesh, LineString, LinearRing,
    MultiLineString, MultiPoint, MultiPolygon, Point, Point2, Polygon, Segment,
};

const NAN: f64 = f64::NAN;

const fn pt(x: f64, y: f64) -> Point2<f64> {
    Point::new([x, y])
}

fn ring(points: &[[f64; 2]]) -> LinearRing<f64> {
    LinearRing::from_open(points.iter().copied().map(Point::new).collect()).unwrap()
}

fn square(min: f64, max: f64) -> LinearRing<f64> {
    ring(&[[min, min], [max, min], [max, max], [min, max]])
}

fn polygon(rings: &[LinearRing<f64>]) -> Polygon<f64> {
    Polygon::new(rings[0].clone(), rings[1..].to_vec())
}

fn rect(a: [f64; 2], b: [f64; 2]) -> Aabb<f64> {
    Aabb::from_corners(Point::new(a), Point::new(b))
}

fn line(points: &[[f64; 2]]) -> LineString<f64> {
    LineString::new(points.iter().copied().map(Point::new).collect()).unwrap()
}

#[test]
fn intersections() {
    let s = |a: [f64; 2], b: [f64; 2]| Segment::new(Point::new(a), Point::new(b));
    let base = s([0.0, 0.0], [4.0, 0.0]);
    let with = |t| segment_intersection(&base, &t);
    use SegmentIntersection::{Crossing, Disjoint, Overlapping, Touching};
    assert_eq!(
        with(s([1.0, -1.0], [1.0, 1.0])),
        Some(Crossing(pt(1.0, 0.0)))
    );
    assert_eq!(
        with(s([1.0, 0.0], [1.0, 1.0])),
        Some(Touching(pt(1.0, 0.0)))
    );
    assert_eq!(
        with(s([4.0, 0.0], [9.0, 0.0])),
        Some(Touching(pt(4.0, 0.0)))
    );
    assert_eq!(with(s([5.0, 0.0], [9.0, 0.0])), Some(Disjoint));
    assert_eq!(
        with(s([9.0, 0.0], [3.0, 0.0])),
        Some(Overlapping(s([3.0, 0.0], [4.0, 0.0])))
    );
    // Segments reduced to a point.
    assert_eq!(
        with(s([2.0, 0.0], [2.0, 0.0])),
        Some(Touching(pt(2.0, 0.0)))
    );
    assert_eq!(with(s([2.0, 1.0], [2.0, 1.0])), Some(Disjoint));
    assert_eq!(with(s([NAN, 1.0], [2.0, 1.0])), None);
    // Nearly parallel: the point stays on both bounding boxes.
    let flat = s([0.0, 1e-300], [4.0, -1e-300]);
    // 1e-300 is below the domain of the predicate.
    assert_eq!(with(flat), None);
    let Some(Crossing(p)) = with(s([0.0, 1e-100], [4.0, -1e-100])) else {
        panic!("the segments cross");
    };
    assert!(p.distance(pt(2.0, 0.0)) < 1e-12);
}

#[test]
fn hulls() {
    let hull = |points: &[[f64; 2]], side| {
        let points: Vec<_> = points.iter().copied().map(Point::new).collect();
        convex_hull(&points, side).map(|h| h.into_iter().map(Point::to_array).collect::<Vec<_>>())
    };
    let (skip, include) = (SidePoints::Skip, SidePoints::Include);
    assert_eq!(hull(&[], skip), Some(vec![]));
    assert_eq!(hull(&[[1.0, 1.0]; 5], include), Some(vec![[1.0, 1.0]]));
    let aligned = [[2.0, 2.0], [0.0, 0.0], [1.0, 1.0]];
    assert_eq!(hull(&aligned, skip), Some(vec![[0.0, 0.0], [2.0, 2.0]]));
    assert_eq!(
        hull(&aligned, include),
        Some(vec![[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]])
    );
    assert_eq!(hull(&[[0.0, 0.0], [NAN, 1.0]], skip), None);
}

#[test]
fn simplification() {
    let zigzag = line(&[[0.0, 0.0], [1.0, 0.1], [2.0, -0.1], [3.0, 5.0], [4.0, 0.0]]);
    let expected = line(&[[0.0, 0.0], [2.0, -0.1], [3.0, 5.0], [4.0, 0.0]]);
    assert_eq!(zigzag.simplify(0.5), expected);
    for tolerance in [0.0, -1.0, NAN] {
        assert_eq!(zigzag.simplify(tolerance), zigzag);
        assert_eq!(zigzag.simplify_by_area(tolerance), zigzag);
    }
    // The corner of area 0.15 goes first, then the next one is measured again.
    assert_eq!(zigzag.simplify_by_area(1.0), expected);
    let empty = LineString::<f64>::new(vec![]).unwrap();
    assert_eq!(empty.simplify(1.0), empty);
    assert_eq!(empty.simplify_by_area(1.0), empty);
    // Holes, then polygons, disappear when they are too small.
    let both = MultiPolygon(vec![polygon(&[square(0.0, 10.0), square(1.0, 2.0)])]);
    assert_eq!(
        both.simplify(3.0),
        MultiPolygon(vec![polygon(&[square(0.0, 10.0)])])
    );
    assert_eq!(both.simplify(30.0), MultiPolygon(vec![]));
}

#[test]
fn distances() {
    let a = [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]].map(Point::new);
    let back = [a[2], a[1], a[0]];
    assert_eq!(hausdorff_distance(&a, &back), Some(0.0));
    assert_eq!(frechet_distance(&a, &back), Some(2.0));
    assert_eq!(hausdorff_distance(&a, &[pt(0.0, 3.0)]), Some(13_f64.sqrt()));
    assert_eq!(hausdorff_distance::<f64, 2>(&a, &[]), None);
    assert_eq!(frechet_distance(&a, &[pt(NAN, 0.0)]), None);
}

#[test]
fn validation_tells_what_and_where() {
    use ValidationErrorKind as Kind;
    let outer = square(0.0, 10.0);
    let cases = [
        (polygon(&[square(0.0, NAN)]), Kind::InvalidCoordinate, None),
        (
            polygon(&[ring(&[[0.0, 0.0], [1.0, 1.0], [0.0, 0.0]])]),
            Kind::TooFewPoints,
            None,
        ),
        // Bow tie.
        (
            polygon(&[ring(&[[0.0, 0.0], [2.0, 2.0], [2.0, 0.0], [0.0, 2.0]])]),
            Kind::SelfIntersection,
            Some(pt(1.0, 1.0)),
        ),
        // Spike.
        (
            polygon(&[ring(&[
                [0.0, 0.0],
                [4.0, 0.0],
                [9.0, 0.0],
                [4.0, 0.0],
                [4.0, 4.0],
            ])]),
            Kind::SelfIntersection,
            None,
        ),
        // Two squares drawn as one ring.
        (
            polygon(&[ring(&[
                [0.0, 0.0],
                [1.0, 0.0],
                [1.0, 1.0],
                [2.0, 1.0],
                [2.0, 2.0],
                [1.0, 2.0],
                [1.0, 1.0],
                [0.0, 1.0],
            ])]),
            Kind::RingSelfTouch,
            Some(pt(1.0, 1.0)),
        ),
        (
            polygon(&[outer.clone(), square(20.0, 21.0)]),
            Kind::HoleOutside,
            None,
        ),
        (
            polygon(&[square(4.0, 5.0), outer.clone()]),
            Kind::HoleOutside,
            None,
        ),
        (
            polygon(&[outer.clone(), square(1.0, 9.0), square(2.0, 3.0)]),
            Kind::NestedHoles,
            Some(pt(2.0, 2.0)),
        ),
        (
            polygon(&[outer.clone(), outer.clone()]),
            Kind::SelfIntersection,
            None,
        ),
        // Crosses the outer ring at two corners, without crossing a side.
        (
            polygon(&[
                ring(&[[0.0, 0.0], [4.0, 4.0], [0.0, 8.0]]),
                ring(&[[1.0, 4.0], [4.0, 4.0], [6.0, 5.0], [6.0, 3.0], [4.0, 4.0]]),
            ]),
            Kind::RingSelfTouch,
            Some(pt(4.0, 4.0)),
        ),
        // The hole touches the outer ring at two corners.
        (
            polygon(&[
                outer.clone(),
                ring(&[[0.0, 5.0], [5.0, 4.0], [10.0, 5.0], [5.0, 6.0]]),
            ]),
            Kind::DisconnectedInterior,
            None,
        ),
    ];
    for (polygon, kind, location) in cases {
        let errors = polygon.validate();
        let found = errors.iter().find(|e| e.kind == kind);
        let found = found.unwrap_or_else(|| panic!("{kind:?} not in {errors:?}"));
        if let Some(location) = location {
            assert_eq!(found.location, location);
        }
        assert!(!polygon.is_valid());
    }
}

#[test]
fn rings_may_touch_at_a_point() {
    // A chain of holes from one side, which does not reach the other.
    let chain = [
        square(0.0, 10.0),
        ring(&[[0.0, 5.0], [2.0, 4.0], [3.0, 5.0], [2.0, 6.0]]),
        ring(&[[3.0, 5.0], [5.0, 4.0], [6.0, 5.0], [5.0, 6.0]]),
    ];
    let touching = polygon(&chain);
    assert_eq!(touching.validate(), vec![]);
    assert_eq!(triangulate(&touching).unwrap().area(), touching.area());
    // Two holes on each side of a square, whatever the direction of the side.
    let mut rings = vec![square(0.0, 10.0)];
    for x in [2.0, 7.0] {
        rings.push(ring(&[[x, 0.0], [x + 1.0, 1.0], [x - 1.0, 1.0]]));
        rings.push(ring(&[[x, 10.0], [x + 1.0, 9.0], [x - 1.0, 9.0]]));
        rings.push(ring(&[[0.0, x], [1.0, x + 0.5], [1.0, x - 0.5]]));
        rings.push(ring(&[[10.0, x], [9.0, x + 0.5], [9.0, x - 0.5]]));
    }
    let sides = polygon(&rings);
    assert_eq!(sides.validate(), vec![]);
    let mesh = triangulate(&sides).unwrap();
    assert!((mesh.area() - sides.area()).abs() < 1e-12);
    // The outline has 4 corners, 8 points added to the sides, and 3 points per hole.
    assert_eq!(mesh.triangles().len(), 4 + 8 + 3 * 8 - 2);
    // Three holes around one point do not enclose anything.
    let petals = polygon(&[
        square(0.0, 10.0),
        ring(&[[5.0, 5.0], [7.0, 5.0], [7.0, 6.0]]),
        ring(&[[5.0, 5.0], [5.0, 7.0], [4.0, 7.0]]),
        ring(&[[5.0, 5.0], [4.0, 3.0], [5.0, 3.0]]),
    ]);
    assert_eq!(petals.validate(), vec![]);
    assert!((triangulate(&petals).unwrap().area() - petals.area()).abs() < 1e-12);
    // But three holes in a triangle do.
    let cycle = polygon(&[
        square(0.0, 10.0),
        ring(&[[2.0, 2.0], [8.0, 2.0], [5.0, 1.0]]),
        ring(&[[8.0, 2.0], [5.0, 8.0], [9.0, 8.0]]),
        ring(&[[5.0, 8.0], [2.0, 2.0], [1.0, 8.0]]),
    ]);
    assert_eq!(
        cycle.validate()[0].kind,
        ValidationErrorKind::DisconnectedInterior
    );
    // All corners of the hole are on the outer ring.
    let inner = ring(&[[5.0, 0.0], [10.0, 5.0], [5.0, 10.0], [0.0, 5.0]]);
    let errors = polygon(&[square(0.0, 10.0), inner]).validate();
    assert!(
        errors
            .iter()
            .all(|e| e.kind == ValidationErrorKind::DisconnectedInterior)
    );
    assert!(!errors.is_empty());
}

#[test]
fn validity_of_collections() {
    let (a, b) = (
        polygon(&[square(0.0, 10.0), square(2.0, 8.0)]),
        polygon(&[square(3.0, 7.0)]),
    );
    let island = MultiPolygon(vec![a, b.clone()]);
    assert!(island.is_valid());
    // An island that fills the corners of the lake.
    let nested = MultiPolygon(vec![b.clone(), polygon(&[square(0.0, 10.0)])]);
    assert_eq!(
        nested.validate()[0].kind,
        ValidationErrorKind::NestedPolygons
    );
    // The elements of a collection may overlap.
    let collection = GeometryCollection(vec![b.clone().into(), b.into(), pt(1.0, 1.0).into()]);
    assert!(Geometry::from(collection).is_valid());
    assert!(!line(&[[1.0, 1.0], [1.0, 1.0]]).is_valid());
    assert!(!Geometry::from(MultiPoint(vec![pt(NAN, 0.0)])).is_valid());
    assert!(Polygon::<f64>::empty().is_valid());
}

#[test]
fn triangulations() {
    assert_eq!(
        triangulate(&Polygon::<f64>::empty())
            .unwrap()
            .triangles()
            .len(),
        0
    );
    assert_eq!(
        triangulate(&polygon(&[square(0.0, NAN)])),
        Err(Error::OutsideDomain)
    );
    let flat = polygon(&[ring(&[[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]])]);
    assert_eq!(triangulate(&flat), Err(Error::InvalidPolygon));
    // Points on the sides, clockwise ring, repeated point.
    let sides = ring(&[
        [0.0, 0.0],
        [0.0, 1.0],
        [0.0, 2.0],
        [2.0, 2.0],
        [2.0, 2.0],
        [2.0, 0.0],
        [1.0, 0.0],
    ]);
    let mesh = triangulate(&polygon(&[sides])).unwrap();
    assert_eq!((mesh.area(), mesh.vertices().len()), (4.0, 6));
    assert!(IndexedMesh::new(vec![pt(0.0, 0.0)], vec![[0, 0, 1]]).is_err());
}

#[test]
fn clipping_cuts_polygons_into_separate_parts() {
    // A comb with two teeth, cut above its base.
    let comb = polygon(&[ring(&[
        [0.0, 0.0],
        [5.0, 0.0],
        [5.0, 4.0],
        [4.0, 4.0],
        [4.0, 1.0],
        [1.0, 1.0],
        [1.0, 4.0],
        [0.0, 4.0],
    ])]);
    let teeth = comb.clip_by_rect(&rect([-1.0, 2.0], [9.0, 9.0])).unwrap();
    assert_eq!((teeth.0.len(), teeth.area()), (2, 4.0));
    assert_eq!(teeth.validate(), vec![]);
    // Exactly along a side of the comb.
    let teeth = comb.clip_by_rect(&rect([-1.0, 1.0], [9.0, 9.0])).unwrap();
    assert_eq!((teeth.0.len(), teeth.area()), (2, 6.0));
    assert_eq!(teeth.validate(), vec![]);
    let base = comb.clip_by_rect(&rect([-1.0, 0.0], [9.0, 1.0])).unwrap();
    assert_eq!((base.0.len(), base.area()), (1, 5.0));
    // Touching a side from the outside gives nothing.
    assert_eq!(
        comb.clip_by_rect(&rect([5.0, 0.0], [9.0, 9.0])),
        Some(MultiPolygon(vec![]))
    );
}

#[test]
fn clipping_polygons_with_holes() {
    let frame = polygon(&[square(0.0, 10.0), square(4.0, 6.0)]);
    let clip = |a, b| frame.clip_by_rect(&rect(a, b)).unwrap();
    // Through the hole: no hole is left.
    let half = clip([5.0, -1.0], [20.0, 20.0]);
    assert_eq!(
        (half.0.len(), half.0[0].holes().len(), half.area()),
        (1, 0, 48.0)
    );
    // Around the hole: it stays.
    let around = clip([3.0, 3.0], [20.0, 20.0]);
    assert_eq!(
        (around.0.len(), around.0[0].holes().len(), around.area()),
        (1, 1, 45.0)
    );
    // A band through the hole: two parts.
    let band = clip([-1.0, 4.5], [20.0, 5.5]);
    assert_eq!((band.0.len(), band.area()), (2, 8.0));
    // Inside the hole, inside the frame, and around all of it.
    assert_eq!(clip([4.5, 4.5], [5.5, 5.5]), MultiPolygon(vec![]));
    assert_eq!(clip([1.0, 1.0], [2.0, 2.0]).area(), 1.0);
    assert_eq!(
        clip([0.0, 0.0], [10.0, 10.0]),
        MultiPolygon(vec![frame.clone()])
    );
    assert_eq!(
        polygon(&[square(0.0, NAN)]).clip_by_rect(&rect([0.0, 0.0], [1.0, 1.0])),
        None
    );
}

#[test]
fn clipping_lines() {
    let path = line(&[[-1.0, 1.0], [5.0, 1.0], [5.0, 3.0], [1.0, 3.0], [2.0, 3.5]]);
    let parts = path.clip_by_rect(&rect([0.0, 0.0], [4.0, 4.0])).unwrap();
    let expected = [
        line(&[[0.0, 1.0], [4.0, 1.0]]),
        line(&[[4.0, 3.0], [1.0, 3.0], [2.0, 3.5]]),
    ];
    assert_eq!(parts.0, expected);
    // Through a corner only, and along a side.
    let unit = rect([0.0, 0.0], [1.0, 1.0]);
    assert_eq!(
        line(&[[-1.0, 1.0], [1.0, -1.0]])
            .clip_by_rect(&unit)
            .unwrap()
            .0,
        []
    );
    let side = line(&[[0.0, 0.0], [1.0, 0.0]]);
    assert_eq!(side.clip_by_rect(&unit).unwrap().0, [side]);
    let points = Geometry::from(MultiPoint(vec![pt(1.0, 1.0), pt(2.0, 2.0)]));
    let expected = Geometry::from(MultiPoint(vec![pt(1.0, 1.0)]));
    assert_eq!(points.clip_by_rect(&unit), Some(expected));
}

/// Cuts through a point where a hole touches the outer ring, then beside it.
#[test]
fn clipping_where_rings_touch() {
    let exterior = ring(&[[4.0, 1.0], [5.0, 3.0], [0.0, 5.0]]);
    let hole = ring(&[[2.0, 4.0], [3.0, 3.0], [4.0, 1.0]]);
    let shape = polygon(&[exterior, hole]);
    assert!(shape.is_valid());
    let left = |x| {
        let rect = rect([-1.0, -1.0], [x, 9.0]);
        shape.clip_by_rect(&rect).unwrap()
    };
    // The hole is whole, and only touches the outline at the cut.
    let part = left(4.0);
    assert_eq!((part.0.len(), part.0[0].holes().len()), (1, 1));
    assert!(part.is_valid() && (part.area() - 4.3).abs() < 1e-12);
    // The hole is open: it becomes a part of the outline.
    let part = left(3.5);
    assert!(part.is_valid() && part.0.iter().all(|p| p.holes().is_empty()));
}

/// The outline, a whole hole and an open one touch in a row: they separate two parts.
#[test]
fn clipping_where_holes_separate_the_parts() {
    let whole = ring(&[[0.0, 5.0], [1.0, 4.0], [2.0, 5.0], [1.0, 6.0]]);
    let cut = ring(&[[2.0, 5.0], [8.0, 4.0], [8.0, 6.0]]);
    let shape = polygon(&[square(0.0, 10.0), whole, cut]);
    assert!(shape.is_valid());
    let parts = shape
        .clip_by_rect(&rect([-1.0, -1.0], [5.0, 11.0]))
        .unwrap();
    assert_eq!(parts.0.len(), 2);
    assert!(parts.is_valid());
    assert!(
        parts
            .0
            .iter()
            .all(|p| p.holes().is_empty() && (p.area() - 23.25).abs() < 1e-12)
    );
}

#[test]
fn clipping_decides_exactly() {
    let segment = |a, b| line(&[a, b]);
    // Enters just before its end: the rounded position along the segment is 1.
    let tiny = 2.0_f64.powi(-54);
    let unit = rect([0.0, -1.0], [1.0, 1.0]);
    for ends in [[[-1.0, 0.0], [tiny, 0.0]], [[tiny, 0.0], [-1.0, 0.0]]] {
        let parts = line(&ends).clip_by_rect(&unit).unwrap().0;
        let expected = ends.map(|[x, y]| [x.max(0.0), y]);
        assert_eq!(parts, [line(&expected)]);
    }
    // Through a corner: exactly there, or nothing if it only touches it.
    let corner = segment([0.0, -5.0], [3.0, -2.0]).clip_by_rect(&rect([1.0, -4.0], [4.0, 0.0]));
    assert_eq!(corner.unwrap().0, [segment([1.0, -4.0], [3.0, -2.0])]);
    let touching = segment([0.0, 1.0], [2.0, 3.0]).clip_by_rect(&rect([0.5, 0.0], [1.0, 2.0]));
    assert_eq!(touching.unwrap().0, [segment([0.5, 1.5], [1.0, 2.0])]);
    let outside = segment([0.0, 1.0], [2.0, 3.0]).clip_by_rect(&rect([1.0, 0.0], [3.0, 2.0]));
    assert_eq!(outside.unwrap().0, []);
    // Lines on a side of the box are in it.
    let side = segment([-5.0, 1.0], [5.0, 1.0]).clip_by_rect(&unit);
    assert_eq!(side.unwrap().0, [segment([0.0, 1.0], [1.0, 1.0])]);
}

#[test]
fn clipping_at_the_limits_of_the_domain() {
    // Differences overflow.
    let m = 2.0_f32.powi(127);
    let half = Aabb::from_corners(Point::new([0.0, -1.0]), Point::new([m, 5.0]));
    let points = |list: &[[f32; 2]]| list.iter().copied().map(Point::new).collect::<Vec<_>>();
    let triangle = LinearRing::from_open(points(&[[-m, 0.0], [m, 2.0], [-m, 4.0]])).unwrap();
    let parts = Polygon::new(triangle, vec![]).clip_by_rect(&half).unwrap();
    let mut corners = parts.0[0].exterior().unwrap().points()[1..].to_vec();
    corners.sort_by(|a, b| a.as_array().partial_cmp(b.as_array()).unwrap());
    assert_eq!(corners, points(&[[0.0, 1.0], [0.0, 3.0], [m, 2.0]]));
    let across = LineString::new(points(&[[-m, 1.0], [m, 1.0]])).unwrap();
    let parts = across.clip_by_rect(&half).unwrap().0;
    assert_eq!(parts[0].points(), points(&[[0.0, 1.0], [m, 1.0]]));

    // A crossing too small for the predicates, which the next side removes.
    let m = 2.0_f64.powi(-485);
    let triangle = polygon(&[ring(&[[-1.0, -m], [3.0, 2.0 * m], [-1.0, 3.0 * m]])]);
    let parts = triangle
        .clip_by_rect(&rect([0.0, 0.0], [4.0, 4.0 * m]))
        .unwrap();
    assert_eq!(parts.0.len(), 1);
    assert_eq!(parts.validate(), vec![]);
    assert!(parts.0[0].covers(&pt(1.0, m)));

    // The box is checked even if there is nothing to clip.
    let huge = rect([0.0, 0.0], [1e200, 1.0]);
    assert_eq!(MultiLineString::<f64>(vec![]).clip_by_rect(&huge), None);
    assert_eq!(MultiPolygon::<f64>(vec![]).clip_by_rect(&huge), None);
    assert_eq!(GeometryCollection::<f64>(vec![]).clip_by_rect(&huge), None);
}

#[test]
fn crossings_stay_in_both_boxes() {
    let (m, big) = (f32::from_bits(1), f32::MAX);
    let segment = |a, b| Segment::new(Point::new(a), Point::new(b));
    let crossing = segment_intersection(
        &segment([m, -big], [m, big]),
        &segment([0.0, 0.0], [2.0 * m, 0.0]),
    );
    let expected = SegmentIntersection::Crossing(Point::new([m, 0.0]));
    assert_eq!(crossing, Some(expected));
}

#[test]
fn simplification_measures_precisely() {
    let keeps = |points: [[f64; 2]; 3], simple: LineString<f64>| simple == line(&points);
    // 0.63 away, but the closest point is rounded to the point itself.
    let m = 1e16;
    let far = [[m, m], [m, m + 2.0], [m + 10.0, m + 30.0]];
    assert!(keeps(far, line(&far).simplify(0.5)));
    assert!(!keeps(far, line(&far).simplify(0.7)));
    // An area of exactly 1.5.
    let corner = [[0.0, 0.0], [1.0, 1.0], [1.0, 4.0]];
    assert!(keeps(corner, line(&corner).simplify_by_area(1.5)));
    assert!(!keeps(corner, line(&corner).simplify_by_area(1.6)));
    let aligned = [[0.0, 0.0], [1e8, 1e8], [2e8, 2e8]];
    assert!(!keeps(aligned, line(&aligned).simplify_by_area(1e-9)));
    assert!(!keeps(aligned, line(&aligned).simplify(0.0)));
    // Differences or products overflow.
    let wide = [[-1e308, 0.0], [0.0, 1.0], [1e308, 0.0]];
    assert!(keeps(wide, line(&wide).simplify_by_area(1.0)));
    assert!(!keeps(wide, line(&wide).simplify_by_area(1.5e308)));
    assert!(keeps(wide, line(&wide).simplify(0.9)));
    assert!(!keeps(wide, line(&wide).simplify(1.1)));
    let aligned = [[-1e308, -1e308], [0.0, 0.0], [1e308, 1e308]];
    assert!(!keeps(aligned, line(&aligned).simplify_by_area(1.0)));
    assert!(!keeps(aligned, line(&aligned).simplify(1.0)));
    let tiny = [[0.0, 0.0], [1e-200, 1e-200], [2e-200, 0.0]];
    assert!(keeps(tiny, line(&tiny).simplify(0.9e-200)));
    assert!(!keeps(tiny, line(&tiny).simplify(1.1e-200)));
    // In space.
    let points = [[0.0, 0.0, 0.0], [1.0, 2.0, 2.0], [2.0, 0.0, 0.0]].map(Point::new);
    let space = LineString::new(points.to_vec()).unwrap();
    assert_eq!(space.simplify(2.8), space);
    assert_eq!(space.simplify(2.9).points().len(), 2);
    assert_eq!(space.simplify_by_area(2.8), space);
    assert_eq!(space.simplify_by_area(2.9).points().len(), 2);
}

#[test]
fn clipping_finds_the_same_points_from_any_part_of_a_side() {
    let clip = |p: &Polygon<f64>, a, b| {
        let parts = p.clip_by_rect(&rect(a, b)).unwrap();
        assert_eq!(parts.validate(), vec![]);
        parts
    };
    let has = |parts: &MultiPolygon<f64>, p| {
        let mut rings = parts.0.iter().flat_map(Polygon::rings);
        rings.any(|r| r.points().contains(&p))
    };
    // The estimate of the position along the segment is 1.
    let long = line(&[[-2.0_f64.powi(54), 2.0_f64.powi(54)], [1.0, 0.0]]);
    let part = long.clip_by_rect(&rect([0.0, -2.0], [1.0, 2.0])).unwrap();
    let y = part.0[0].points()[0].y();
    assert!((y - 1.0).abs() < 1e-15, "{y}");

    // A hole touches the side that is cut, exactly at the cut.
    let exterior = [[0.0, 6.0], [5.0, 11.0], [5.0, 16.0], [0.0, 11.0]];
    let hole = ring(&[[1.0, 7.0], [2.0, 10.0], [3.0, 10.0]]);
    let parts = clip(
        &polygon(&[ring(&exterior), hole.clone()]),
        [1.0, 0.0],
        [6.0, 20.0],
    );
    assert!(has(&parts, pt(1.0, 7.0)));
    assert!((parts.area() - (20.0 - hole.area())).abs() < 1e-12);
    // The same side, whole or with one more point.
    let with_point = [[0.0, 6.0], [2.0, 8.0], [5.0, 11.0], [0.0, 1.0]];
    for points in [exterior, with_point] {
        assert!(has(
            &clip(&polygon(&[ring(&points)]), [1.0, 0.0], [6.0, 20.0]),
            pt(1.0, 7.0)
        ));
    }

    // Crosses x = 0 just above y = 1, then y = 1 much farther.
    let e = f64::EPSILON;
    let triangle = polygon(&[ring(&[[-2.0, 1.0 + e], [2.0, 1.0 - e / 2.0], [2.0, 3.0]])]);
    let below = clip(&triangle, [0.0, 0.0], [2.0, 1.0]);
    let above = clip(&triangle, [0.0, 1.0], [2.0, 3.0]);
    let points = above.0[0].rings()[0].points();
    let seam = points
        .iter()
        .find(|p| p.y() == 1.0 && p.x() > 0.0 && p.x() < 2.0)
        .unwrap();
    assert!((seam.x() - 2.0 / 3.0).abs() < 1e-15);
    assert!(below.0.is_empty() || has(&below, *seam));
}

#[test]
fn simplification_with_very_different_sizes() {
    let keeps = |points: [[f64; 2]; 3], simple: LineString<f64>| simple == line(&points);
    let flat = [[0.0, 0.0], [5e307, 1e-100], [1e308, 0.0]];
    assert!(keeps(flat, line(&flat).simplify(1e-101)));
    assert!(!keeps(flat, line(&flat).simplify(1.1e-100)));
    let short = [[1e308, 0.0], [1e308, 1e-100], [-1e308, 1e308]];
    assert!(keeps(short, line(&short).simplify_by_area(0.9e208)));
    assert!(!keeps(short, line(&short).simplify_by_area(1.1e208)));
}

#[test]
fn boolean_operations_on_special_cases() {
    let floating = PrecisionModel::Floating;
    let one = |p: &Polygon<f64>| MultiPolygon(vec![p.clone()]);
    let a = polygon(&[square(0.0, 10.0)]);
    // A hole that touches the outline at a corner stays a hole.
    let corner = polygon(&[ring(&[[0.0, 0.0], [4.0, 2.0], [2.0, 4.0]])]);
    let result = a.difference(&corner).unwrap();
    assert_eq!(result.0.len(), 1);
    assert_eq!((result.0[0].holes().len(), result.validate()), (1, vec![]));
    // Holes in a hole, and a polygon inside it.
    let frame = a.difference(&polygon(&[square(1.0, 9.0)])).unwrap();
    let inner = polygon(&[square(2.0, 8.0), square(3.0, 7.0)]);
    let nested = frame.union(&inner).unwrap();
    assert_eq!((nested.0.len(), nested.area()), (2, 36.0 + 20.0));
    assert!(nested.0.iter().all(|p| p.holes().len() == 1));
    assert_eq!(
        nested.union(&polygon(&[square(0.5, 9.5)])).unwrap().area(),
        100.0
    );
    // Nothing in common but a side, or a corner.
    for far in [
        square(10.0, 20.0),
        ring(&[[10.0, 2.0], [12.0, 2.0], [12.0, 5.0], [10.0, 5.0]]),
    ] {
        let b = polygon(&[far]);
        assert_eq!(a.intersection(&b).unwrap().0, []);
        assert_eq!(a.difference(&b).unwrap().area(), 100.0);
    }
    // Empty ones, and the direction of rings.
    let empty = Polygon::<f64>::empty();
    assert_eq!(a.union(&empty).unwrap(), one(&a));
    assert_eq!(a.intersection(&empty).unwrap().0, []);
    let reversed = polygon(&[a.rings()[0].clone().reversed()]);
    assert_eq!(a.symmetric_difference(&reversed).unwrap().0, []);
    assert_eq!(union_all::<f64>(&[], floating).unwrap().0, []);
    // Reduced to nothing on the grid.
    let grid = PrecisionModel::Fixed { scale: 0.01 };
    assert_eq!(a.boolean(&empty, BooleanOp::Union, grid).unwrap().0, []);

    let nan = polygon(&[ring(&[[0.0, 0.0], [1.0, 0.0], [NAN, 1.0]])]);
    assert_eq!(a.union(&nan), Err(Error::OutsideDomain));
    // The crossing is too close to zero for the predicates.
    let m = 2.0_f64.powi(-485);
    let thin = polygon(&[ring(&[[-1.0, -m], [3.0, 2.0 * m], [-1.0, 3.0 * m]])]);
    let right = polygon(&[ring(&[[0.0, -1.0], [4.0, -1.0], [4.0, 1.0], [0.0, 1.0]])]);
    assert_eq!(thin.intersection(&right).unwrap().validate(), vec![]);
}

/// On a coarse grid, coordinates of the domain may become too small for the predicates.
#[test]
fn tiny_coordinates_on_a_grid() {
    let tiny = 2.0_f64.powi(-485);
    let segments = [Segment::new(pt(tiny, 0.0), pt(4.0, 4.0))];
    let grid = PrecisionModel::Fixed { scale: 0.25 };
    let parts = split_at_intersections(&segments, grid).unwrap();
    let parts: Vec<_> = parts.iter().map(|p| p.segment).collect();
    assert_eq!(parts, [Segment::new(pt(0.0, 0.0), pt(4.0, 4.0))]);
}
