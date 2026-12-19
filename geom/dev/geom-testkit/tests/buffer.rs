// SPDX-License-Identifier: MIT OR Apache-2.0
//! Buffers: compared with distances at random points, with exact areas, and with JTS.
#![allow(clippy::float_cmp, clippy::unwrap_used)] // Test code.

use core::f64::consts::PI;

use geom_algo::{BooleanOps, Buffer, BufferStyle, Cap, Error, Join, Validate, union_all};
use geom_core::{
    Aabb, Area, BoundingBox, ClosestPoint, Contains, Geometry, GeometryCollection, LineString,
    LinearRing, Location, MultiPoint, MultiPolygon, Perimeter, Point, Point2, Polygon, Vector,
};
use geom_testkit::{jts, point, polygon};
use proptest::collection::vec;
use proptest::prelude::*;

/// Line with corners anywhere, or on a small grid: aligned, repeated, coming back. Or made of
/// many short sides.
fn line() -> impl Strategy<Value = LineString<f64>> {
    let grid = [0..5_i32, 0..5_i32].prop_map(|p| Point::new(p.map(|x| f64::from(2 * x - 4))));
    let walk = (point(5.0), vec(point(0.5), 2..120)).prop_map(|(mut place, steps)| {
        let next = |step: Point2<f64>| {
            place += step.to_vector();
            place
        };
        steps.into_iter().map(next).collect::<Vec<_>>()
    });
    prop_oneof![vec(point(10.0), 2..12), vec(grid, 2..12), walk]
        .prop_map(|points| LineString::new(points).unwrap())
}

fn shape() -> impl Strategy<Value = Geometry<f64>> {
    let centered = || {
        (polygon(), point(8.0)).prop_map(|(polygon, shift)| {
            let shift = shift - polygon.bounding_box().unwrap().center();
            let ring = |r: &LinearRing<f64>| {
                LinearRing::new(r.points().iter().map(|p| *p + shift).collect()).unwrap()
            };
            let mut rings = polygon.rings().iter().map(ring);
            let exterior = rings.next().unwrap();
            Polygon::new(exterior, rings.collect())
        })
    };
    let simple = || {
        prop_oneof![
            4 => centered().prop_map(Geometry::from),
            2 => (point(10.0), point(10.0))
                .prop_filter("flat", |(a, b)| (a.x() - b.x()) * (a.y() - b.y()) != 0.0)
                .prop_map(|(a, b)| Polygon::from(Aabb::from_corners(a, b)).into()),
            3 => line().prop_map(Geometry::from),
            1 => point(10.0).prop_map(Geometry::from),
        ]
    };
    prop_oneof![
        3 => simple(),
        1 => vec(simple(), 0..4).prop_map(|g| GeometryCollection(g).into()),
    ]
}

/// Polygons of a geometry.
fn surfaces(geometry: &Geometry<f64>) -> Vec<Polygon<f64>> {
    match geometry {
        Geometry::Polygon(g) => vec![g.clone()],
        Geometry::GeometryCollection(g) => g.0.iter().flat_map(surfaces).collect(),
        _ => vec![],
    }
}

/// Whether a line turns back exactly: its corner has no straight sides that meet.
fn turns_back(geometry: &Geometry<f64>) -> bool {
    match geometry {
        Geometry::LineString(g) => {
            let mut points = g.points().to_vec();
            points.dedup();
            if g.is_closed() {
                points.extend(points.get(1).copied());
            }
            points.windows(3).any(|p| {
                let [u, v] = [p[1] - p[0], p[2] - p[1]];
                u.x() * v.y() == u.y() * v.x() && u.dot(v) < 0.0
            })
        }
        Geometry::GeometryCollection(g) => g.0.iter().any(turns_back),
        _ => false,
    }
}

/// Distance to a surface, 0 inside.
fn distance_to(geometry: &Geometry<f64>, p: Point2<f64>) -> f64 {
    let is_in =
        |g: &Polygon<f64>| MultiPolygon(vec![g.clone()]).locate(&p) == Some(Location::Inside);
    if surfaces(geometry).iter().any(is_in) {
        return 0.0;
    }
    match geometry {
        Geometry::GeometryCollection(g) => {
            g.0.iter()
                .map(|g| distance_to(g, p))
                .fold(f64::INFINITY, f64::min)
        }
        _ => geometry.distance(p).unwrap_or(f64::INFINITY),
    }
}

proptest! {
    #[test]
    fn buffers_are_within_the_distance(
        shape in shape(),
        distance in prop_oneof![0.01..1.0_f64, 1.0..15.0_f64],
        quarter_segments in 1..20_u16,
        points in vec(point(25.0), 40),
    ) {
        let style = BufferStyle { quarter_segments, ..BufferStyle::default() };
        let buffer = shape.buffer_with(distance, &style).unwrap();
        prop_assert_eq!(buffer.validate(), vec![]);
        // Arcs pass inside the circle, and twice as far from it around small details.
        let least = distance * (PI / f64::from(4 * quarter_segments)).cos().powi(2);
        for p in points {
            let d = distance_to(&shape, p);
            match buffer.locate(&p) {
                Some(Location::Inside) => prop_assert!(d < distance + 1e-9, "{} {:?}", d, p),
                _ => prop_assert!(d > least - 1e-9, "{} {:?}", d, p),
            }
        }
    }

    /// What is inside, at some distance of the outline.
    #[test]
    fn negative_buffers_stay_away_from_the_outline(
        shape in shape(),
        distance in prop_oneof![0.01..1.0_f64, 1.0..6.0_f64],
        points in vec(point(15.0), 40),
    ) {
        let distance: f64 = distance;
        let buffer = shape.buffer(-distance).unwrap();
        prop_assert_eq!(buffer.validate(), vec![]);
        let surface = union_all(&surfaces(&shape), geom_algo::PrecisionModel::Floating).unwrap();
        let least = distance * (PI / 32.0).cos().powi(2);
        let segments = || surface.0.iter().flat_map(Polygon::rings).flat_map(|r| r.segments());
        for p in points {
            let d = segments().map(|s| s.distance(p).unwrap()).fold(f64::INFINITY, f64::min);
            let is_in = surface.locate(&p) == Some(Location::Inside);
            match buffer.locate(&p) {
                Some(Location::Inside) => prop_assert!(is_in && d > least - 1e-9, "{} {:?}", d, p),
                _ => prop_assert!(!is_in || d < distance + 1e-9, "{} {:?}", d, p),
            }
        }
    }

    /// Straight corners contain round ones, which contain cut ones.
    #[test]
    fn styles_contain_each_other(shape in shape(), distance in 0.01..5.0_f64, is_flat: bool) {
        if turns_back(&shape) {
            return Ok(());
        }
        let area = |join, cap, distance| {
            let style = BufferStyle { join, cap, quarter_segments: 16 };
            let buffer = shape.buffer_with(distance, &style).unwrap();
            prop_assert_eq!(buffer.validate(), vec![]);
            Ok(buffer)
        };
        let miter = Join::Miter { limit: f64::INFINITY };
        for distance in [distance, -distance] {
            let [small, round, large] = [
                area(Join::Bevel, Cap::Flat, distance)?,
                area(Join::Round, if is_flat { Cap::Flat } else { Cap::Round }, distance)?,
                area(miter, if is_flat { Cap::Flat } else { Cap::Square }, distance)?,
            ];
            let [inner, outer] = if distance > 0.0 { [&small, &large] } else { [&large, &small] };
            let tolerance = 1e-9 * (1.0 + outer.area().min(1e6));
            if outer.area() < 1e6 {
                // Round corners are slightly too narrow around small details.
                let sides = small.perimeter() + round.perimeter() + large.perimeter();
                let narrow = 0.0025 * distance.abs() * sides;
                prop_assert!(inner.difference(&round).unwrap().area() < tolerance + narrow);
                prop_assert!(round.difference(outer).unwrap().area() < tolerance + narrow);
            }
        }
    }
}

#[test]
fn exact_areas() {
    let square = Polygon::from(Aabb::from_corners(
        Point::new([0.0, 0.0]),
        Point::new([8.0, 8.0]),
    ));
    let style = |join, cap| BufferStyle {
        join,
        cap,
        quarter_segments: 8,
    };
    let miter = style(Join::Miter { limit: 5.0 }, Cap::Square);
    let bevel = style(Join::Bevel, Cap::Flat);
    let area = |distance, style| square.buffer_with(distance, style).unwrap().area();
    assert_eq!(area(1.0, &miter), 100.0);
    assert_eq!(area(1.0, &bevel), 98.0);
    assert_eq!(area(-1.0, &miter), 36.0);
    assert_eq!(area(0.0, &miter), 64.0);
    assert_eq!(area(-4.0, &miter), 0.0);
    // A hole smaller than the buffer disappears.
    let hole = LinearRing::from_open(
        [[3.0, 3.0], [3.0, 5.0], [5.0, 5.0], [5.0, 3.0]]
            .map(Point::new)
            .to_vec(),
    );
    let ring = Polygon::new(square.exterior().unwrap().clone(), vec![hole.unwrap()]);
    assert_eq!(ring.buffer_with(1.5, &miter).unwrap().area(), 121.0);
    assert_eq!(ring.buffer_with(0.5, &miter).unwrap().area(), 80.0);

    let p = Point::new([3.0, 4.0]);
    assert_eq!(p.buffer_with(2.0, &miter).unwrap().area(), 16.0);
    assert!(p.buffer_with(2.0, &bevel).unwrap().0.is_empty());
    let circle: MultiPolygon<f64> = p.buffer(2.0).unwrap();
    assert_eq!(circle.0[0].exterior().unwrap().points().len(), 33);
    assert!((circle.area() - 64.0 * (PI / 16.0).sin()).abs() < 1e-12);
    let line = LineString::new([[0.0, 0.0], [5.0, 0.0]].map(Point::new).to_vec()).unwrap();
    assert_eq!(line.buffer_with(1.0, &miter).unwrap().area(), 14.0);
    assert_eq!(line.buffer_with(1.0, &bevel).unwrap().area(), 10.0);
    assert!(line.buffer(-1.0).unwrap().0.is_empty());

    // Squares side by side: their common side is not an outline.
    let next = Polygon::from(Aabb::from_corners(
        Point::new([8.0, 0.0]),
        Point::new([16.0, 8.0]),
    ));
    let both = MultiPolygon(vec![square, next]);
    assert_eq!(both.buffer_with(-1.0, &miter).unwrap().area(), 84.0);
}

#[test]
fn unusual_arguments() {
    let p = Point::new([1.0, 2.0]);
    for distance in [f64::NAN, f64::INFINITY] {
        assert_eq!(p.buffer(distance), Err(Error::InvalidDistance));
    }
    assert_eq!(
        Point::new([f64::NAN, 0.0]).buffer(1.0),
        Err(Error::OutsideDomain)
    );
    assert!(MultiPoint::<f64>(vec![]).buffer(1.0).unwrap().0.is_empty());
    let style = BufferStyle {
        quarter_segments: 0,
        ..BufferStyle::default()
    };
    assert_eq!(p.buffer_with(1.0, &style).unwrap().area(), 2.0);
    // Too small to change the coordinates.
    assert!(p.buffer(1e-30).unwrap().area() < 1e-15);
    let tiny = Point::new([0.0, 0.0]).buffer(1e-140).unwrap();
    assert_eq!(tiny.0.len(), 1);
}

/// Sides much shorter than the distance are grouped, which must not show.
#[test]
fn small_details() {
    let flat = |join| BufferStyle {
        join,
        cap: Cap::Flat,
        quarter_segments: 8,
    };
    let round = flat(Join::Round);
    // A straight line: nothing goes beyond its flat ends. Groups are slightly too narrow.
    let points = (0..=100_u32).map(|i| Point::new([f64::from(i) / 10.0, 0.0]));
    let straight = LineString::new(points.collect()).unwrap();
    let area = straight.buffer_with(2.0, &round).unwrap().area();
    assert!(39.9 < area && area < 40.0 + 1e-9, "{area}");

    // A square, whose corners have the chosen joins.
    let side = |i: u32| f64::from(i.min(40)) / 4.0;
    let around = (0..=160_u32).map(|i| {
        let [right, up, left, down] = [0, 40, 80, 120].map(|start| side(i.saturating_sub(start)));
        Point::new([right - left, up - down])
    });
    let around: Vec<_> = around.collect();
    let square = Polygon::new(LinearRing::new(around.clone()).unwrap(), vec![]);
    let area = |join| square.buffer_with(2.0, &flat(join)).unwrap().area();
    let [bevel, full] = [100.0 + 80.0 + 8.0, 196.0];
    assert!((area(Join::Bevel) - bevel).abs() < 1e-9);
    assert!((area(Join::Miter { limit: 1.4 }) - bevel).abs() < 1e-9);
    assert!((area(Join::Miter { limit: 1.5 }) - full).abs() < 1e-9);
    // A closed line has no ends.
    let closed = LineString::new(around).unwrap();
    let difference = closed.buffer(2.0).unwrap();
    let difference = difference.symmetric_difference(&closed.buffer_with(2.0, &round).unwrap());
    assert!(difference.unwrap().area() < 1e-9);

    // Points as far from each other as the ends of a segment of an arc.
    let around = |points: &[[f64; 2]]| {
        let points = points.iter().map(|p| Point::new(*p)).collect();
        MultiPoint(points).buffer(1.0).unwrap()
    };
    let half = (PI / 32.0).sin() * 0.999;
    let close = around(&[[-half, 0.0], [half, 0.0], [0.0, -0.01]]);
    let is_in = |y: f64| close.locate(&Point::new([0.0, y])) == Some(Location::Inside);
    assert!(is_in(0.99) && !is_in(0.998));
    let aligned = around(&[[0.0, 0.0], [0.05, 0.0], [0.1, 0.0]]);
    assert!(3.2 < aligned.area() && aligned.area() < 3.34);
    let same = around(&[[1.0, 1.0]; 3]);
    assert!(3.05 < same.area() && same.area() < 3.13);
}

/// Buffers of JTS, whose arcs do not have their points at the same places.
#[test]
fn buffers_of_jts() {
    let folders = ["general", "misc", "robust", "failure"];
    let files: Vec<_> = folders.iter().flat_map(|name| jts::files(name)).collect();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let mut failures = Vec::new();
    for (name, expected_count) in [("buffer", [152, 152]), ("bufferMitredJoin", [5, 5])] {
        let (mut count, mut compared) = (0, 0);
        let mut style = BufferStyle::default();
        if name == "bufferMitredJoin" {
            style.join = Join::Miter { limit: 5.0 };
        }
        let Some(cases) = jts::cases(&files, name) else {
            eprintln!("skipped: run scripts/fetch-data jts");
            return;
        };
        for case in cases {
            let argument = case.b.as_ref().or(case.parameter.as_ref());
            let distance = argument.and_then(|d| d.trim().parse::<f64>().ok());
            let (Some(a), Some(distance)) = (jts::read(&case.a), distance) else {
                println!("not read: {} {:?}", case.name, case.b);
                continue;
            };
            // With a distance in the second argument, the third one is the number of segments.
            let mut style = style;
            if let (Some(_), Some(quarter)) = (&case.b, &case.parameter) {
                style.quarter_segments = quarter.trim().parse().unwrap();
            }
            let buffer = a.buffer_with(distance, &style).unwrap();
            count += 1;
            assert_eq!(buffer.validate(), vec![], "{}", case.name);
            let Some(expected) = jts::read(&case.expected) else {
                continue;
            };
            let expected =
                union_all(&surfaces_of(&expected), geom_algo::PrecisionModel::Floating).unwrap();
            let difference = buffer.symmetric_difference(&expected).unwrap().area();
            // The largest distance between an arc and its segments, all along.
            let limit = 0.005 * distance.abs() * (expected.perimeter() + buffer.perimeter());
            compared += 1;
            let is_wrongly_empty = buffer.0.is_empty() != expected.0.is_empty();
            if difference > limit || is_wrongly_empty {
                failures.push(format!(
                    "{} {name} {distance}: {} instead of {}, difference {difference}, limit {limit}\n  {:.200}",
                    case.name, buffer.area(), expected.area(), case.a
                ));
            }
        }
        println!("{name}: {count} cases, {compared} compared");
        assert_eq!([count, compared], expected_count, "{name}");
    }
    failures.iter().for_each(|f| println!("{f}"));
    assert!(failures.is_empty());
}

fn surfaces_of(geometry: &Geometry<f64>) -> Vec<Polygon<f64>> {
    match geometry {
        Geometry::MultiPolygon(g) => g.0.clone(),
        g => surfaces(g)
            .into_iter()
            .filter(|g| g.exterior().is_some())
            .collect(),
    }
}

/// Around lines that turn in circles: many sides moved meet, and the result is simple.
#[test]
fn spiral() {
    let points = (0..400_u32).map(|i| {
        let angle = f64::from(i) * 0.1;
        Point::origin() + Vector::new([angle.cos(), angle.sin()]) * (angle / PI)
    });
    let line = LineString::new(points.collect()).unwrap();
    let thin = line.buffer(0.1).unwrap();
    assert_eq!((thin.0.len(), thin.0[0].holes().len()), (1, 0));
    // The turns touch each other.
    let full = line.buffer(1.01).unwrap();
    assert_eq!((full.0.len(), full.0[0].holes().len()), (1, 0));
    assert!(full.area() > 1.9 * thin.area());
}

#[test]
fn square_ends_with_short_sides() {
    let line =
        |x: &[f64]| LineString::new(x.iter().map(|x| Point::new([*x, 0.0])).collect()).unwrap();
    let style = BufferStyle {
        cap: Cap::Square,
        ..BufferStyle::default()
    };
    for count in [4_u32, 5, 9, 40] {
        let points: Vec<_> = (0..=count)
            .map(|i| f64::from(i) / f64::from(count) / 8.0)
            .collect();
        let [fine, coarse] =
            [line(&points), line(&[0.0, 0.125])].map(|line| line.buffer_with(1.0, &style).unwrap());
        // Sides smaller than the segments of arcs are moved by 0.5% less.
        let difference = fine.symmetric_difference(&coarse).unwrap().area();
        let largest = if count < 40 {
            1e-12
        } else {
            2.0 * 0.005 * 0.125
        };
        assert!(difference < largest, "{count}: {difference}");
        assert_eq!(coarse.area(), 4.25);
    }
}

/// Groups are looked for only where they are possible: this took a time in n².
#[test]
fn flat_ends_with_many_short_sides() {
    let points = (0..=20_000).map(|i| Point::new([f64::from(i) / 160_000.0, 0.0]));
    let style = BufferStyle {
        cap: Cap::Flat,
        ..BufferStyle::default()
    };
    let points: Vec<_> = points.collect();
    let around = MultiPoint(points.iter().map(|_| points[0]).collect());
    assert!(around.buffer_with(1.0, &style).unwrap().0.is_empty());
    let line = LineString::new(points).unwrap();
    assert!((line.buffer_with(1.0, &style).unwrap().area() - 0.25).abs() < 1e-9);
}

#[test]
fn buffers_of_huge_numbers() {
    let power = |n: i32| 2_f32.powi(n);
    let line = |a: [f32; 2], b: [f32; 2]| LineString::new([a, b].map(Point::new).to_vec()).unwrap();
    let flat = BufferStyle {
        cap: Cap::Flat,
        ..BufferStyle::default()
    };
    let m = power(127);
    let strip = line([-m, 0.0], [m, 0.0]).buffer_with(1.0, &flat).unwrap();
    let mut corners = strip.0[0].exterior().unwrap().points()[1..].to_vec();
    corners.sort_by(|p, q| p.to_array().partial_cmp(&q.to_array()).unwrap());
    let expected = [[-m, -1.0], [-m, 1.0], [m, -1.0], [m, 1.0]].map(Point::new);
    assert_eq!(corners, expected);

    let round = line([0.0, 0.0], [power(72), power(72)])
        .buffer(power(70))
        .unwrap();
    let small = line([0.0, 0.0], [4.0, 4.0]).buffer(1.0).unwrap();
    let count = |g: &MultiPolygon<f32>| g.0[0].exterior().unwrap().points().len();
    assert_eq!((count(&round), count(&small)), (35, 35));
}

#[test]
fn sharp_mitre() {
    let tiny = 2_f64.powi(-30);
    let points = [[0.0, 0.0], [1.0, 0.0], [0.0, tiny]].map(Point::new);
    let line = LineString::new(points.to_vec()).unwrap();
    let style = BufferStyle {
        join: Join::Miter {
            limit: f64::INFINITY,
        },
        cap: Cap::Flat,
        ..BufferStyle::default()
    };
    let buffer = line.buffer_with(1.0, &style).unwrap();
    let points = buffer.0.iter().flat_map(|g| g.exterior().unwrap().points());
    let farthest = points
        .copied()
        .max_by(|p, q| p.x().total_cmp(&q.x()))
        .unwrap();
    assert!(
        farthest.distance(Point::new([1.0 + 2.0 / tiny, -1.0])) < 10.0,
        "{farthest:?}"
    );
    // A line that comes back has no such point.
    let back = LineString::new(
        [[0.0, 0.0], [1.0, 0.0], [0.0, 0.0]]
            .map(Point::new)
            .to_vec(),
    );
    let buffer = back.unwrap().buffer_with(1.0, &style).unwrap();
    assert_eq!(buffer.area(), 2.0);
}

#[test]
fn coordinates_that_are_refused() {
    let points = [[0.0, 0.0], [f64::NAN, 0.0], [2.0, 0.0], [0.0, 0.0]].map(Point::new);
    let line = Geometry::from(LineString::new(points.to_vec()).unwrap());
    let ring = LinearRing::new(points.to_vec()).unwrap();
    let polygon = Geometry::from(Polygon::new(ring, vec![]));
    let point = Geometry::from(points[1]);
    for geometry in [line, polygon, point] {
        for join in [Join::Round, Join::Bevel, Join::Miter { limit: 5.0 }] {
            let style = BufferStyle {
                join,
                ..BufferStyle::default()
            };
            for distance in [-1.0, 0.0, 1.0] {
                assert_eq!(
                    geometry.buffer_with(distance, &style),
                    Err(Error::OutsideDomain)
                );
            }
        }
    }
}
