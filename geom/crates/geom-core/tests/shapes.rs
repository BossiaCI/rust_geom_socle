// SPDX-License-Identifier: MIT OR Apache-2.0
//! Known values and degenerate shapes. Properties are tested in `geom-testkit`.
#![cfg(feature = "std")]
#![allow(clippy::float_cmp, clippy::std_instead_of_core, clippy::unwrap_used)] // Test code.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use geom_core::{
    Aabb, Arc, Area, BoundingBox, Centroid, Circle, ClosestPoint, Contains, Ellipse, Error,
    Geometry, GeometryCollection, Length, Line, LineString, LinearRing, Location, MultiLineString,
    MultiPoint, MultiPolygon, Perimeter, Point, Point2, Polygon, Ray, Rectangle, Segment,
    SignedArea, Triangle, Vector,
};
use geom_num::Orientation;

const fn pt<T>(x: T, y: T) -> Point2<T> {
    Point::new([x, y])
}

fn ring<T: geom_num::Scalar, const K: usize>(points: [[T; 2]; K]) -> LinearRing<T> {
    LinearRing::from_open(points.map(Point::new).to_vec()).unwrap()
}

fn line<const K: usize>(points: [[f64; 2]; K]) -> LineString<f64> {
    LineString::new(points.map(Point::new).to_vec()).unwrap()
}

/// Square from (0, 0) to (4, 4), with a hole from (1, 1) to (2, 2).
fn square_with_hole() -> Polygon<f64> {
    Polygon::new(
        ring([[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]]),
        vec![ring([[1.0, 1.0], [2.0, 1.0], [2.0, 2.0], [1.0, 2.0]])],
    )
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * b.abs().max(1.0)
}

fn near(a: Option<Point2<f64>>, b: Point2<f64>) -> bool {
    a.is_some_and(|a| a.distance(b) < 1e-12)
}

#[test]
fn constructors_check_their_input() {
    let points = |n: usize| vec![pt(0.0, 0.0); n];
    let too_few = |required, actual| Error::TooFewPoints { required, actual };
    assert_eq!(LineString::new(points(1)), Err(too_few(2, 1)));
    assert!(LineString::new(points(0)).is_ok());
    assert_eq!(LinearRing::new(points(3)), Err(too_few(4, 3)));
    assert_eq!(LinearRing::from_open(points(2)), Err(too_few(3, 2)));
    let open = vec![pt(0, 0), pt(1, 0), pt(1, 1), pt(0, 1)];
    assert_eq!(LinearRing::new(open), Err(Error::RingNotClosed));
    for bad in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(Circle::new(pt(0.0, 0.0), bad), Err(Error::InvalidLength));
        assert_eq!(
            Arc::new(pt(0.0, 0.0), 1.0, 0.0, bad * 7.0),
            Err(Error::InvalidAngle)
        );
    }
}

#[test]
fn area_perimeter_and_centroid_with_a_hole() {
    let polygon = square_with_hole();
    assert_eq!(polygon.area(), 15.0);
    assert_eq!(polygon.perimeter(), 20.0);
    // (16 × 2 − 1 × 1.5) / 15
    let c = 30.5 / 15.0;
    assert!(near(polygon.centroid(), pt(c, c)));
    // The direction of the rings does not matter.
    let reversed = Polygon::new(
        polygon.exterior().unwrap().clone().reversed(),
        vec![polygon.holes()[0].clone().reversed()],
    );
    assert_eq!(reversed.area(), 15.0);
    assert!(near(reversed.centroid(), pt(c, c)));
}

#[test]
fn areas_of_integers_are_exact_halves_without_overflow() {
    let triangle = Triangle::new(pt(0, 0), pt(1, 0), pt(0, 1));
    assert_eq!(triangle.area(), 0.5);
    assert_eq!(
        Triangle::new(pt(0, 0), pt(0, 1), pt(1, 0)).signed_area(),
        -0.5
    );
    let huge = Aabb::from_corners(pt(i32::MIN, i32::MIN), pt(i32::MAX, i32::MAX));
    let side = f64::from(u32::MAX);
    assert_eq!(huge.area(), side * side);
    let max = (1_i64 << 62) - 1;
    let huge = Aabb::from_corners(pt(-max, -max), pt(max, max));
    assert!(close(huge.area(), 2_f64.powi(126)));
}

#[test]
fn small_shapes_far_from_the_origin_keep_their_digits() {
    // A square of 1 m in UTM coordinates, in f32: products need more digits than f32 has.
    let far = Aabb::from_corners(pt(500_000.0_f32, 8_000_000.0), pt(500_001.0, 8_000_001.0));
    let polygon = Polygon::from(far);
    assert_eq!(polygon.area(), 1.0);
    let shift = 1e9;
    let polygon = Polygon::from(Triangle::new(
        pt(shift, shift),
        pt(shift + 3.0, shift),
        pt(shift, shift + 3.0),
    ));
    assert!(
        polygon
            .centroid()
            .unwrap()
            .distance(pt(shift + 1.0, shift + 1.0))
            < 1e-6
    );
}

#[test]
fn centroid_uses_the_highest_dimension() {
    for i in 1..1000 {
        // Back and forth on a line, up to rounding: the parts of the area cancel out.
        let (a, b) = (pt(0.1, 0.7), pt(0.1 * f64::from(i), 10.0 / f64::from(i)));
        let points = [0.0, 1.0, 0.3, 0.8, 0.1].map(|t| a.lerp(b, t));
        let flat = Polygon::new(LinearRing::from_open(points.to_vec()).unwrap(), vec![]);
        let center = flat.centroid().unwrap();
        assert!(
            flat.bounding_box().unwrap().distance(center).unwrap() < 1e-12,
            "{flat:?}"
        );
    }
    assert!(near(
        line([[1.0, 1.0], [1.0, 1.0]]).centroid(),
        pt(1.0, 1.0)
    ));
    let mixed = GeometryCollection(vec![
        pt(100.0, 100.0).into(),
        line([[50.0, 0.0], [60.0, 0.0]]).into(),
        Polygon::from(Aabb::from_corners(pt(0.0, 0.0), pt(2.0, 2.0))).into(),
    ]);
    assert!(near(mixed.centroid(), pt(1.0, 1.0)));
    assert_eq!(Geometry::<f64>::from(Polygon::empty()).centroid(), None);
    assert!(near(
        MultiPoint(vec![pt(0.0, 0.0), pt(2.0, 4.0)]).centroid(),
        pt(1.0, 2.0)
    ));
}

#[test]
fn measures_of_mixed_collections() {
    let g = Geometry::from(GeometryCollection(vec![
        pt(9.0, 9.0).into(),
        line([[0.0, 0.0], [3.0, 4.0]]).into(),
        square_with_hole().into(),
        MultiPolygon(vec![square_with_hole(), Polygon::empty()]).into(),
    ]));
    assert_eq!((g.area(), g.length(), g.perimeter()), (30.0, 5.0, 40.0));
    assert_eq!(
        g.bounding_box(),
        Some(Aabb::from_corners(pt(0.0, 0.0), pt(9.0, 9.0)))
    );
    assert_eq!(GeometryCollection::<f64>(vec![]).bounding_box(), None);
}

#[test]
fn location_in_a_polygon_with_a_hole() {
    use Location::{Boundary, Inside, Outside};
    let polygon = square_with_hole();
    let cases = [
        (pt(3.0, 3.0), Inside),
        (pt(3.0, 1.0), Inside),   // Level with corners of the hole.
        (pt(1.5, 1.5), Outside),  // In the hole.
        (pt(1.0, 1.5), Boundary), // On the hole.
        (pt(2.0, 2.0), Boundary),
        (pt(4.0, 4.0), Boundary), // Corner.
        (pt(2.0, 0.0), Boundary), // Horizontal side.
        (pt(0.0, 2.0), Boundary), // Vertical side.
        (pt(-1.0, 0.0), Outside), // Aligned with a side.
        (pt(5.0, 4.0), Outside),
        (pt(4.0_f64.next_up(), 2.0), Outside),
        (pt(4.0_f64.next_down(), 2.0), Inside),
    ];
    for (p, expected) in cases {
        assert_eq!(polygon.locate(&p), Some(expected), "{p:?}");
        assert_eq!(polygon.contains(&p), expected == Inside);
        assert_eq!(polygon.covers(&p), expected != Outside);
    }
    assert_eq!(polygon.locate(&pt(f64::NAN, 0.0)), None);
    assert_eq!(polygon.locate(&pt(1e300, 0.0)), None);
    let invalid = ring([[0.0, 0.0], [4.0, 0.0], [f64::NAN, 4.0]]);
    assert_eq!(invalid.locate(&pt(9.0, 9.0)), None);
    assert_eq!(Polygon::<f64>::empty().locate(&pt(0.0, 0.0)), Some(Outside));
    assert_eq!(MultiPolygon::<f64>(vec![]).locate(&pt(0.0, f64::NAN)), None);
}

#[test]
fn location_in_a_flat_ring() {
    let flat = ring([[0, 0], [2, 2], [4, 4]]);
    assert_eq!(flat.locate(&pt(1, 1)), Some(Location::Boundary));
    assert_eq!(flat.locate(&pt(1, 2)), Some(Location::Outside));
}

#[test]
fn location_on_lines() {
    use Location::{Boundary, Inside, Outside};
    let a = line([[0.0, 0.0], [2.0, 0.0], [2.0, 2.0]]);
    assert_eq!(a.locate(&pt(0.0, 0.0)), Some(Boundary));
    assert_eq!(a.locate(&pt(2.0, 0.0)), Some(Inside));
    assert_eq!(a.locate(&pt(1.0, 1.0)), Some(Outside));
    assert_eq!(a.locate(&pt(3.0, 0.0)), Some(Outside)); // Aligned, beyond the end.
    let closed = line([[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 0.0]]);
    assert!(closed.is_closed());
    assert_eq!(closed.locate(&pt(0.0, 0.0)), Some(Inside));
    // The end of two lines is not on the boundary of both together, that of three is.
    let star = |n| MultiLineString(vec![line([[0.0, 0.0], [1.0, 1.0]]); n]);
    assert_eq!(star(2).locate(&pt(0.0, 0.0)), Some(Inside));
    assert_eq!(star(3).locate(&pt(0.0, 0.0)), Some(Boundary));
}

#[test]
fn orientation_of_rings() {
    use Orientation::{Clockwise, Collinear, CounterClockwise};
    let square = ring([[0, 0], [4, 0], [4, 4], [0, 4]]);
    assert_eq!(square.orientation(), Some(CounterClockwise));
    assert_eq!(square.clone().reversed().orientation(), Some(Clockwise));
    assert_eq!(
        ring([[0, 0], [1, 1], [2, 2]]).orientation(),
        Some(Collinear)
    );
    assert_eq!(
        ring([[7, 7], [7, 7], [7, 7]]).orientation(),
        Some(Collinear)
    );
    // Repeated points at the leftmost corner.
    let repeated = ring([[0, 0], [0, 0], [4, 0], [4, 4], [0, 0]]);
    assert_eq!(repeated.orientation(), Some(CounterClockwise));
    assert_eq!(
        ring([[0.0, 0.0], [f64::NAN, 1.0], [1.0, 1.0]]).orientation(),
        None
    );

    let wrong = Polygon::new(
        square.clone().reversed(),
        vec![ring([[1, 1], [2, 1], [2, 2]])],
    );
    let oriented = wrong.oriented();
    assert_eq!(
        oriented.exterior().unwrap().orientation(),
        Some(CounterClockwise)
    );
    assert_eq!(oriented.holes()[0].orientation(), Some(Clockwise));
    assert_eq!(oriented.clone().oriented(), oriented);
}

#[test]
fn boxes() {
    let a = Aabb::from_corners(pt(2, 0), pt(0, 2));
    let b = Aabb::from_corners(pt(2, 1), pt(5, 5));
    let far = Aabb::from_corners(pt(8, 8), pt(9, 9));
    assert_eq!((a.min(), a.max()), (pt(0, 0), pt(2, 2)));
    assert_eq!(
        a.intersection(&b),
        Some(Aabb::from_corners(pt(2, 1), pt(2, 2)))
    );
    assert_eq!(a.intersection(&far), None);
    assert_eq!(a.union(&far), Aabb::from_corners(pt(0, 0), pt(9, 9)));
    assert_eq!(a.locate(&pt(1, 1)), Some(Location::Inside));
    assert_eq!(a.locate(&pt(2, 1)), Some(Location::Boundary));
    assert_eq!(a.locate(&pt(2, 3)), Some(Location::Outside));
    let cube = Aabb::from_corners(Point::new([0.0; 3]), Point::new([1.0; 3]));
    assert_eq!(
        cube.closest_point(Point::new([2.0, 0.5, -1.0])),
        Some(Point::new([1.0, 0.5, 0.0]))
    );
    assert_eq!(cube.locate(&Point::new([0.5, 0.5, f64::NAN])), None);
}

#[test]
fn closest_points_of_lines() {
    let (a, b) = (pt(0.0, 0.0), pt(4.0, 0.0));
    let segment = Segment::new(a, b);
    assert_eq!(segment.closest_point(pt(1.0, 5.0)), Some(pt(1.0, 0.0)));
    assert_eq!(segment.closest_point(pt(-3.0, 4.0)), Some(a));
    assert_eq!(segment.distance(pt(7.0, 4.0)), Some(5.0));
    assert_eq!(Segment::new(a, a).distance(pt(3.0, 4.0)), Some(5.0));
    let (line, ray) = (Line::through(a, b).unwrap(), Ray::through(a, b).unwrap());
    assert_eq!(line.closest_point(pt(-3.0, 4.0)), Some(pt(-3.0, 0.0)));
    assert_eq!(ray.closest_point(pt(-3.0, 4.0)), Some(a));
    assert_eq!(Line::through(a, a), None);
    assert_eq!(LineString::<f64>::new(vec![]).unwrap().distance(a), None);
}

#[test]
fn closest_points_of_surfaces() {
    let polygon = square_with_hole();
    assert_eq!(polygon.distance(pt(3.0, 3.0)), Some(0.0));
    assert_eq!(polygon.distance(pt(7.0, 8.0)), Some(5.0));
    // In the hole: its outline is the closest.
    assert_eq!(polygon.closest_point(pt(1.5, 1.25)), Some(pt(1.5, 1.0)));
    assert_eq!(polygon.distance(pt(f64::NAN, 0.0)), None);
    let both = MultiPolygon(vec![polygon, Polygon::empty()]);
    assert_eq!(both.distance(pt(7.0, 8.0)), Some(5.0));
}

#[test]
fn circles() {
    let circle = Circle::new(pt(1.0, 1.0), 2.0).unwrap();
    assert!(close(circle.area(), 4.0 * PI));
    assert!(close(circle.perimeter(), 4.0 * PI));
    assert_eq!(circle.locate(&pt(3.0, 1.0)), Some(Location::Boundary));
    assert_eq!(circle.locate(&pt(1.0, 1.0)), Some(Location::Inside));
    assert_eq!(circle.distance(pt(4.0, 5.0)), Some(3.0));
    assert_eq!(circle.closest_point(pt(1.5, 1.0)), Some(pt(1.5, 1.0)));
    let point = Circle::new(pt(1.0, 1.0), 0.0).unwrap();
    assert_eq!(point.locate(&pt(1.0, 1.0)), Some(Location::Boundary));
    assert_eq!(point.locate(&pt(1.0, 2.0)), Some(Location::Outside));
}

#[test]
fn turned_rectangles() {
    let axis = Vector::new([1.0, 1.0]).normalize().unwrap();
    let r = Rectangle::new(pt(1.0, 1.0), axis, 4.0, 2.0).unwrap();
    assert!(close(r.area(), 8.0) && close(r.perimeter(), 12.0));
    assert!(close(Polygon::from(r).area(), 8.0));
    let along = axis * 1.0;
    assert_eq!(
        r.locate(&(pt(1.0, 1.0) + along * 1.9)),
        Some(Location::Inside)
    );
    assert_eq!(
        r.locate(&(pt(1.0, 1.0) + along * 2.1)),
        Some(Location::Outside)
    );
    assert!(near(
        r.closest_point(pt(1.0, 1.0) + along * 5.0),
        pt(1.0, 1.0) + along * 2.0
    ));
    let b = Aabb::from_corners(pt(0.0, 0.0), pt(4.0, 2.0));
    assert_eq!(Rectangle::from(b).bounding_box(), Some(b));
}

#[test]
fn ellipses() {
    let axis = Vector::new([0.0, 1.0]).normalize().unwrap();
    let e = Ellipse::new(pt(1.0, 1.0), axis, 5.0, 3.0).unwrap();
    assert!(close(e.area(), 15.0 * PI));
    // Reference: 4 a E(e), with the complete elliptic integral of the second kind.
    assert!(close(e.perimeter(), 25.526_998_863_398_13));
    let round = Ellipse::new(pt(0.0, 0.0), axis, 2.0, 2.0).unwrap();
    assert!(close(round.perimeter(), 4.0 * PI));
    let b = e.bounding_box().unwrap();
    assert!(near(Some(b.min()), pt(-2.0, -4.0)) && near(Some(b.max()), pt(4.0, 6.0)));
    assert_eq!(e.locate(&pt(1.0, 5.9)), Some(Location::Inside));
    assert_eq!(e.locate(&pt(4.1, 1.0)), Some(Location::Outside));
    assert!(near(e.closest_point(pt(1.0, 9.0)), pt(1.0, 6.0)));
    assert!(near(e.closest_point(pt(-7.0, 1.0)), pt(-2.0, 1.0)));
    assert_eq!(e.closest_point(pt(f64::NAN, 1.0)), None);
    // Flat ellipse: a segment.
    let flat = Ellipse::new(pt(0.0, 0.0), axis, 5.0, 0.0).unwrap();
    assert_eq!((flat.area(), flat.perimeter()), (0.0, 20.0));
    assert!(near(flat.closest_point(pt(3.0, 2.0)), pt(0.0, 2.0)));
    assert!(near(flat.closest_point(pt(3.0, 9.0)), pt(0.0, 5.0)));
}

#[test]
fn arcs() {
    // Three quarters of a turn, clockwise from the top: through the right, bottom and left.
    let arc = Arc::new(pt(0.0, 0.0), 2.0, FRAC_PI_2, -1.5 * PI).unwrap();
    assert!(close(arc.length(), 3.0 * PI));
    assert!(near(Some(arc.at(1.0)), pt(-2.0, 0.0)));
    let b = arc.bounding_box().unwrap();
    assert!(near(Some(b.min()), pt(-2.0, -2.0)) && near(Some(b.max()), pt(2.0, 2.0)));
    assert!(near(arc.closest_point(pt(5.0, 0.0)), pt(2.0, 0.0)));
    // In the missing quarter: the closest end.
    assert!(near(arc.closest_point(pt(-1.0, 5.0)), pt(0.0, 2.0)));
    assert_eq!(arc.distance(pt(0.0, 0.0)), Some(2.0));
    let half = Arc::new(pt(0.0, 0.0), 1.0, 0.0, PI).unwrap();
    assert!(near(half.centroid(), pt(0.0, 2.0 / PI)));
    assert!(near(half.bounding_box().map(|b| b.min()), pt(-1.0, 0.0)));
    assert!(near(
        Arc::new(pt(3.0, 3.0), 1.0, 1.0, TAU).unwrap().centroid(),
        pt(3.0, 3.0)
    ));
}

#[test]
fn results_do_not_depend_on_the_unit() {
    for k in [1e-300, 1e-170, 1e150, 1e200, 1e300] {
        let at = |x: f64, y: f64| pt(x * k, y * k);
        let near = |a: Option<Point2<f64>>, b: Point2<f64>| {
            a.is_some_and(|a| (a - b).max_norm() <= 1e-12 * k)
        };
        let segment = Segment::new(at(0.0, 0.0), at(4.0, 0.0));
        assert!(
            near(segment.closest_point(at(1.0, 1.0)), at(1.0, 0.0)),
            "{k:e}"
        );
        let axis = Vector::new([1.0, 0.0]).normalize().unwrap();
        let ellipse = Ellipse::new(at(0.0, 0.0), axis, 5.0 * k, 3.0 * k).unwrap();
        assert!(
            near(ellipse.closest_point(at(9.0, 0.0)), at(5.0, 0.0)),
            "{k:e}"
        );
        let triangle = Triangle::new(at(0.0, 0.0), at(3.0, 0.0), at(0.0, 3.0));
        assert!(
            near(Polygon::from(triangle).centroid(), at(1.0, 1.0)),
            "{k:e}"
        );
    }
}

#[test]
fn points_that_are_not_finite_have_no_closest_point() {
    fn check(shape: &impl ClosestPoint<f64, 2>) {
        for bad in [pt(f64::NAN, 0.0), pt(0.0, f64::INFINITY)] {
            assert_eq!(shape.closest_point(bad), None);
            assert_eq!(shape.distance(bad), None);
        }
    }
    let (a, b) = (pt(0.0, 0.0), pt(4.0, 2.0));
    let axis = Vector::new([1.0, 1.0]).normalize().unwrap();
    check(&a);
    check(&Segment::new(a, b));
    check(&Line::through(a, b).unwrap());
    check(&Ray::through(a, b).unwrap());
    check(&Aabb::from_corners(a, b));
    check(&Rectangle::new(a, axis, 1.0, 1.0).unwrap());
    check(&Circle::new(a, 1.0).unwrap());
    check(&Ellipse::new(a, axis, 2.0, 1.0).unwrap());
    check(&Arc::new(a, 1.0, 0.0, 1.0).unwrap());
    check(&square_with_hole());

    let invalid = line([[0.0, 0.0], [f64::NAN, 1.0], [5.0, 5.0]]);
    assert_eq!(invalid.closest_point(a), None);
    assert_eq!(invalid.centroid(), None);
    assert_eq!(
        MultiPoint(vec![pt(f64::NAN, 0.0), b]).closest_point(a),
        None
    );
}

#[test]
fn differences_may_overflow() {
    let (left, right) = (pt(-1e308_f64, 0.0), pt(1e308, 0.0));
    let segment = Segment::new(left, right);
    assert_eq!(
        segment
            .closest_point(pt(0.0, 0.0))
            .map(|p: Point2<f64>| p.x().abs() < 1e293),
        Some(true)
    );
    assert_eq!(segment.closest_point(pt(1.5e308, 1.0)), Some(right));
    // A short segment, seen from far away.
    let short = Segment::new(pt(0.0, 0.0), pt(1e-320, 0.0));
    assert_eq!(short.closest_point(left), Some(short.start));
    assert_eq!(short.closest_point(right), Some(short.end));

    let far = MultiPoint(vec![pt(-1.5e308, 0.0), left]);
    assert_eq!(far.closest_point(pt(1.5e308, 0.0)), Some(left));

    let line = Line::through(left, right).unwrap();
    assert_eq!(line.direction.into_vector().x(), 1.0);
    let up = pt(-1e308, 1e308);
    let (line, ray) = (
        Line::through(left, up).unwrap(),
        Ray::through(left, up).unwrap(),
    );
    assert_eq!(line.closest_point(pt(1e308, 5.0)), Some(pt(-1e308, 5.0)));
    assert_eq!(ray.closest_point(pt(1e308, 5.0)), Some(pt(-1e308, 5.0)));
    assert_eq!(ray.closest_point(pt(1e308, -5.0)), Some(left));

    let circle = Circle::new(left, 1e307).unwrap();
    assert!(
        circle
            .closest_point(right)
            .unwrap()
            .distance(pt(-9e307, 0.0))
            < 1e293
    );
    let center = Triangle::new(left, right, pt(0.0, 1.0)).centroid().unwrap();
    assert!(close(center.y(), 1.0 / 3.0) && center.x().abs() < 1e293);
}

#[test]
fn results_that_overflow_are_refused() {
    let arc = Arc::new(pt(1e308, 0.0), 1e308, 0.0, 0.0).unwrap();
    assert_eq!(arc.closest_point(pt(1.1e308, 0.0)), None);
    // The middle of this full turn cannot be represented, but its center can.
    let arc = Arc::new(pt(1e308, 0.0), 1e308, PI, TAU).unwrap();
    assert!((arc.centroid().unwrap() - pt(1e308, 0.0)).max_norm() < 1e293);
}

#[test]
fn large_start_angles_keep_the_sweep() {
    let arc = |sweep| Arc::new(pt(0.0, 0.0), 1.0, 1e20, sweep).unwrap();
    let (sin, cos) = 1e20_f64.sin_cos();
    assert!(near(Some(arc(0.0).at(0.0)), pt(cos, sin)));
    assert!(near(arc(0.0).closest_point(pt(1.0, 0.0)), pt(cos, sin)));
    let b = arc(0.0).bounding_box().unwrap();
    assert!(near(Some(b.min()), pt(cos, sin)) && near(Some(b.max()), pt(cos, sin)));
    let quarter = arc(FRAC_PI_2);
    assert!(near(Some(quarter.at(1.0)), pt(-sin, cos)));
}

#[test]
fn ellipses_of_extreme_sizes() {
    let axis = Vector::new([1.0, 0.0]).normalize().unwrap();
    let ellipse = |a, b| Ellipse::new(pt(0.0, 0.0), axis, a, b).unwrap();
    for far in [1e30, 1e200, 1e308] {
        assert!(near(
            ellipse(1.0, 1.0).closest_point(pt(far, 0.0)),
            pt(1.0, 0.0)
        ));
        assert!(near(
            ellipse(2.0, 1.0).closest_point(pt(0.0, -far)),
            pt(0.0, -1.0)
        ));
        let diagonal = ellipse(1.0, 1.0).closest_point(pt(far, far));
        assert!(near(diagonal, pt(0.5_f64.sqrt(), 0.5_f64.sqrt())));
    }
    let nothing = ellipse(0.0, 0.0);
    assert_eq!(nothing.closest_point(pt(3.0, 4.0)), Some(pt(0.0, 0.0)));
    assert_eq!(nothing.perimeter(), 0.0);

    assert!(close(ellipse(1e308, 1e-308).area(), PI));
    assert!(close(ellipse(1e-308, 1e308).area(), PI));
    assert!(close(ellipse(1e150, 1e-200).perimeter() / 1e150, 4.0));
    assert!(close(
        ellipse(3e307, 1e307).perimeter() / 1e307,
        13.364_893_220_555_26
    ));
}

#[test]
fn areas_do_not_overflow_before_the_result() {
    let triangle = Triangle::new(pt(0.0, 0.0), pt(1e308, 0.0), pt(0.0, 2.0));
    assert!(close(triangle.area() / 1e308, 1.0));
    let reversed = Triangle::new(pt(0.0, 0.0), pt(0.0, 2.0), pt(1e308, 0.0));
    assert!(close(reversed.signed_area() / 1e308, -1.0));
    let huge = Aabb::from_corners(pt(-1e308, -1e308), pt(1e308, 1e308));
    assert_eq!(huge.area(), f64::INFINITY);

    // Twice around the largest square: the sum needs 129 bits.
    let m = (1_i64 << 62) - 1;
    let square = [[-m, -m], [m, -m], [m, m], [-m, m]];
    let twice: Vec<_> = square
        .iter()
        .chain(&square)
        .copied()
        .map(Point::new)
        .collect();
    let twice = LinearRing::from_open(twice).unwrap();
    assert!(close(twice.signed_area() / 2_f64.powi(127), 1.0));
    assert!(close(
        twice.reversed().signed_area() / 2_f64.powi(127),
        -1.0
    ));

    // The hole leaves a border of width 1.
    let side = 1_i64 << 60;
    let hole = ring([[1, 1], [side - 1, 1], [side - 1, side - 1], [1, side - 1]]);
    let exterior = ring([[0, 0], [side, 0], [side, side], [0, side]]);
    let border = Polygon::new(exterior, vec![hole]);
    assert_eq!(border.area(), 2_f64.powi(62)); // 2⁶² − 4, rounded.
}

#[test]
fn far_members_do_not_move_the_centroid() {
    let square = Polygon::from(Aabb::from_corners(pt(0.0, 0.0), pt(1.0, 1.0)));
    for far in [1e20, 1e200, 1e308] {
        let point = Geometry::from(pt(far, 0.0));
        for parts in [
            vec![square.clone().into(), point.clone()],
            vec![point, square.clone().into()],
        ] {
            assert!(near(GeometryCollection(parts).centroid(), pt(0.5, 0.5)));
        }
        let lines = GeometryCollection(vec![
            pt(0.0, far).into(),
            line([[0.0, 0.0], [2.0, 0.0]]).into(),
            line([[4.0, 0.0], [4.0, 1.0]]).into(),
        ]);
        assert!(near(lines.centroid(), pt(2.0, 1.0 / 6.0)));
    }
    let large = Polygon::from(Aabb::from_corners(pt(2.0, 0.0), pt(4.0, 2.0)));
    let both = MultiPolygon(vec![square, large]);
    assert!(near(both.centroid(), pt(12.5 / 5.0, 4.5 / 5.0)));
}

#[test]
fn invalid_members_count_in_any_order() {
    let square = Geometry::from(square_with_hole());
    let check = |other: Geometry<f64>, expected: Option<Location>| {
        let mut parts = vec![square.clone(), other];
        for _ in 0..2 {
            parts.reverse();
            let shape = GeometryCollection(parts.clone());
            assert_eq!(shape.locate(&pt(3.0, 3.0)), expected);
            let has_nan = !shape.centroid().is_some_and(|c| c.x() < 3.0);
            assert_eq!(has_nan, parts.iter().any(|g| g.length().is_nan()));
        }
    };
    check(line([[f64::NAN, 1.0], [0.0, 0.0]]).into(), None);
    check(line([[1e300, 1.0], [0.0, 0.0]]).into(), None);
    check(
        line([[3.0, 3.0], [9.0, 9.0]]).into(),
        Some(Location::Inside),
    );

    let nan = pt(f64::NAN, 1.0);
    let o = pt(0.0, 0.0);
    let axis = Vector::new([1.0, 0.0]).normalize().unwrap();
    assert_eq!(Segment::new(o, nan).centroid(), None);
    assert_eq!(Triangle::new(o, o, nan).centroid(), None);
    assert_eq!(Aabb::from_corners(nan, nan).centroid(), None);
    assert_eq!(Circle::new(nan, 1.0).unwrap().centroid(), None);
    assert_eq!(Arc::new(nan, 1.0, 0.0, 1.0).unwrap().centroid(), None);
    assert_eq!(
        Rectangle::new(nan, axis, 1.0, 1.0).unwrap().centroid(),
        None
    );
    assert_eq!(Ellipse::new(nan, axis, 1.0, 1.0).unwrap().centroid(), None);
}
