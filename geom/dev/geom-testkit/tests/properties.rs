// SPDX-License-Identifier: MIT OR Apache-2.0
//! Properties of `geom-core` and `geom-io` on random shapes.
//!
//! `PROPTEST_CASES` sets the number of cases per property (256 by default).
#![allow(
    clippy::cast_precision_loss,
    clippy::float_cmp,
    clippy::std_instead_of_core,
    clippy::unwrap_used
)] // Test code.

use geom_core::num::{Orientation, orient2d};
use geom_core::{
    Area, BoundingBox, Centroid, ClosestPoint, Contains, Ellipse, Location, Perimeter, Point,
    Point2, Polygon, SignedArea, Triangle, Vector,
};
use geom_io::wkt;
use geom_testkit::{geometry, integer_star, nearly_convex, point, polygon, star};
use proptest::prelude::*;

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

/// Position known without winding number: the polygon is a fan of triangles around the
/// origin.
fn locate_in_fan(polygon: &Polygon<i64>, p: Point2<i64>) -> Location {
    let ring = polygon.exterior().unwrap();
    let turn = |a: Point2<i64>, b: Point2<i64>, c: Point2<i64>| {
        (b.x() - a.x()) * (c.y() - a.y()) - (b.y() - a.y()) * (c.x() - a.x())
    };
    let o = Point::origin();
    for s in ring.segments() {
        // In the angle of this triangle, its far side decides.
        if turn(o, s.start, p) >= 0 && turn(o, s.end, p) <= 0 {
            return match turn(s.start, s.end, p) {
                1.. => Location::Inside,
                0 => Location::Boundary,
                _ => Location::Outside,
            };
        }
    }
    unreachable!("the triangles turn around the origin")
}

proptest! {
    /// Pick's theorem, area = inside + boundary / 2 − 1, ties area and location together.
    #[test]
    fn location_is_exact_on_integers(polygon in integer_star(12)) {
        let (mut inside, mut boundary) = (0_i64, 0_i64);
        for (x, y) in (-13..=13).flat_map(|x| (-13..=13).map(move |y| (x, y))) {
            let p = Point::new([x, y]);
            let location = polygon.locate(&p).unwrap();
            prop_assert_eq!(location, locate_in_fan(&polygon, p), "{:?}", p);
            inside += i64::from(location == Location::Inside);
            boundary += i64::from(location == Location::Boundary);
        }
        let sides = polygon.exterior().unwrap().segments().map(|s| s.to_vector());
        prop_assert_eq!(boundary, sides.map(|v| gcd(v.x(), v.y())).sum::<i64>());
        prop_assert_eq!(polygon.area(), (2 * inside + boundary - 2) as f64 / 2.0);
    }

    /// Points rounded onto a side are on the side of it that the exact predicate tells.
    #[test]
    fn location_near_the_boundary_follows_the_predicate(
        (_, polygon) in star(),
        side in any::<prop::sample::Index>(),
        t in 0.01..0.99,
    ) {
        let sides: Vec<_> = polygon.exterior().unwrap().segments().collect();
        let side = sides[side.index(sides.len())];
        let p = side.start.lerp(side.end, t);
        let turn = orient2d(side.start.to_array(), side.end.to_array(), p.to_array()).unwrap();
        let expected = match turn {
            Orientation::CounterClockwise => Location::Inside,
            Orientation::Collinear => Location::Boundary,
            Orientation::Clockwise => Location::Outside,
        };
        prop_assert_eq!(polygon.locate(&p), Some(expected));
        prop_assert_eq!(polygon.locate(&side.start), Some(Location::Boundary));
    }

    /// Area and centroid, from the triangles seen from the center.
    #[test]
    fn area_and_centroid_match_a_triangulation((center, polygon) in star()) {
        let (mut area, mut moment) = (0.0, Vector::zero());
        for s in polygon.exterior().unwrap().segments() {
            let triangle = Triangle::new(center, s.start, s.end);
            prop_assert!(triangle.signed_area() > 0.0);
            area += triangle.area();
            moment += (triangle.centroid().unwrap() - center) * triangle.area();
        }
        prop_assert!((polygon.area() - area).abs() <= 1e-11 * area);
        let centroid = center + moment / area;
        prop_assert!(polygon.centroid().unwrap().distance(centroid) <= 1e-10);
    }

    #[test]
    fn measures_do_not_depend_on_the_first_point_or_direction(polygon in polygon(), k in 0_usize..40) {
        let mut rings = polygon.rings().iter().map(|ring| {
            let mut open = ring.points()[1..].to_vec();
            let middle = k % open.len();
            open.rotate_left(middle);
            open.reverse();
            geom_core::LinearRing::from_open(open).unwrap()
        });
        let other = Polygon::new(rings.next().unwrap(), rings.collect());
        prop_assert!((polygon.area() - other.area()).abs() <= 1e-11 * polygon.area());
        prop_assert!((polygon.perimeter() - other.perimeter()).abs() <= 1e-11 * polygon.perimeter());
        prop_assert!(polygon.centroid().unwrap().distance(other.centroid().unwrap()) <= 1e-9);
        // The generators use the OGC orientation.
        prop_assert_eq!(&polygon.clone().oriented(), &polygon);
        let oriented = other.oriented();
        for (ring, expected) in oriented.rings().iter().zip(polygon.rings()) {
            prop_assert_eq!(ring.orientation(), expected.orientation());
        }
    }

    #[test]
    fn closest_point_is_on_the_shape_and_the_closest(polygon in polygon(), p in point(130.0)) {
        let closest = polygon.closest_point(p).unwrap();
        let distance = polygon.distance(p).unwrap();
        prop_assert_eq!(distance == 0.0, polygon.covers(&p));
        let mut on_outline = f64::INFINITY;
        for side in polygon.rings().iter().flat_map(|ring| ring.segments()) {
            on_outline = on_outline.min(side.distance(closest).unwrap());
            for i in 0..=8 {
                let q = side.start.lerp(side.end, f64::from(i) / 8.0);
                prop_assert!(distance <= p.distance(q) + 1e-12);
            }
        }
        prop_assert!(distance == 0.0 || on_outline <= 1e-12);
        let around = polygon.bounding_box().unwrap();
        prop_assert!(around.distance(p).unwrap() <= distance + 1e-12);
    }

    #[test]
    fn the_centroid_of_a_nearly_convex_polygon_is_inside(polygon in nearly_convex()) {
        prop_assert!(polygon.contains(&polygon.centroid().unwrap()));
    }

    /// The vector to the closest point is perpendicular to the ellipse.
    #[test]
    fn closest_point_of_an_ellipse(
        center in point(10.0),
        direction in point(1.0),
        (a, b) in (0.01..10.0, 0.01..10.0),
        p in point(40.0),
    ) {
        let Some(axis) = direction.to_vector().normalize() else { return Ok(()) };
        let ellipse = Ellipse::new(center, axis, a, b).unwrap();
        let q = ellipse.closest_point(p).unwrap();
        let distance = ellipse.distance(p).unwrap();
        prop_assert_eq!(distance == 0.0, ellipse.covers(&p));
        for i in 0..64 {
            let on_outline = ellipse.at(f64::from(i) * 0.1);
            prop_assert!(distance <= p.distance(on_outline) + 1e-12);
        }
        if distance > 0.0 {
            let v = q - center;
            let ratio = (axis.dot(v) / a).hypot(axis.into_vector().perp_dot(v) / b);
            prop_assert!((ratio - 1.0).abs() <= 1e-9, "{}", ratio);
        }
    }

    #[test]
    fn wkt_round_trip(geometry in geometry()) {
        let text = wkt::write(&geometry);
        let back = wkt::read::<f64>(&text).unwrap();
        prop_assert_eq!(&back, &geometry);
        prop_assert_eq!(wkt::write(&back), text);
    }

    #[test]
    fn wkt_reader_never_panics(text in "[A-Z(), .0-9é-]{0,40}", prefix in "(POINT|POLYGON|MULTIPOINT)?") {
        let _ = wkt::read::<f64>(&(prefix + &text));
    }
}
