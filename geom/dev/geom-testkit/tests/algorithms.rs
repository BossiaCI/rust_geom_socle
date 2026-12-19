// SPDX-License-Identifier: MIT OR Apache-2.0
//! Properties of `geom-algo` on random shapes.
//!
//! `PROPTEST_CASES` sets the number of cases per property. The exit criteria of J4 are 10⁵ for
//! the hull and 10⁴ for the triangulation.
#![allow(clippy::float_cmp, clippy::unwrap_used)] // Test code.

use geom_algo::{
    ClipByRect, SegmentIntersection, SidePoints, Simplify, Validate, convex_hull, frechet_distance,
    hausdorff_distance, segment_intersection, triangulate,
};
use geom_core::num::{Orientation, orient2d};
use geom_core::{
    Aabb, Area, BoundingBox, ClosestPoint, Contains, Length, LineString, LinearRing, Point, Point2,
    Polygon, Segment,
};
use geom_testkit::{many_holes, point, polygon, star, star_with_hole};
use proptest::collection::vec;
use proptest::prelude::*;

/// Points anywhere, on a small grid (aligned and repeated), or nearly on a line.
fn cloud() -> impl Strategy<Value = Vec<Point2<f64>>> {
    let grid = (0..5_i32, 0..5_i32).prop_map(|(x, y)| Point::new([f64::from(x), f64::from(y)]));
    let line = (point(10.0), point(10.0), vec(0.0..1.0, 0..30))
        .prop_map(|(a, b, t)| t.into_iter().map(|t| a.lerp(b, t)).collect());
    prop_oneof![vec(point(10.0), 0..30), vec(grid, 0..30), line]
}

fn small_segment() -> impl Strategy<Value = Segment<i64>> {
    let p = || (0..6_i64, 0..6_i64).prop_map(|(x, y)| Point::new([x, y]));
    (p(), p()).prop_map(|(a, b)| Segment::new(a, b))
}

fn turn(a: Point2<f64>, b: Point2<f64>, c: Point2<f64>) -> Orientation {
    orient2d(a.to_array(), b.to_array(), c.to_array()).unwrap()
}

proptest! {
    #[test]
    fn hull_is_convex_and_contains_all_points(points in cloud()) {
        let hull = convex_hull(&points, SidePoints::Skip).unwrap();
        prop_assert!(hull.iter().all(|p| points.contains(p)));
        let with_sides = convex_hull(&points, SidePoints::Include).unwrap();
        prop_assert!(hull.iter().all(|p| with_sides.contains(p)));
        if hull.len() < 3 {
            for p in &points {
                let line = LineString::new(if hull.len() == 1 { vec![hull[0]; 2] } else { hull.clone() });
                prop_assert!(line.unwrap().covers(p));
                prop_assert!(with_sides.contains(p));
            }
            return Ok(());
        }
        let ring = LinearRing::from_open(hull.clone()).unwrap();
        for i in 0..hull.len() {
            let [a, b, c] = [i, i + 1, i + 2].map(|i| hull[i % hull.len()]);
            prop_assert_eq!(turn(a, b, c), Orientation::CounterClockwise);
        }
        for p in &points {
            prop_assert!(ring.covers(p));
            // The points on the sides, and only them, are in the larger hull.
            let on_side = ring.locate(p) == Some(geom_core::Location::Boundary);
            prop_assert_eq!(with_sides.contains(p), on_side);
        }
    }

    /// Against rational arithmetic on small integers.
    #[test]
    fn intersection_of_integer_segments(s in small_segment(), t in small_segment()) {
        let to_f64 = |s: Segment<i64>| {
            #[allow(clippy::cast_precision_loss)]
            let convert = |p: Point2<i64>| p.map(|x| x as f64);
            Segment::new(convert(s.start), convert(s.end))
        };
        let result = segment_intersection(&to_f64(s), &to_f64(t)).unwrap();
        let reversed = Segment::new(t.end, t.start);
        let other = segment_intersection(&to_f64(reversed), &to_f64(s)).unwrap();

        // Grid points on both segments. Crossings elsewhere come from Cramer's rule.
        let shared: Vec<_> = (0..6).flat_map(|x| (0..6).map(move |y| Point::new([x, y])))
            .filter(|p| s.covers(p) && t.covers(p)).collect();
        let (u, v, w) = (s.to_vector(), t.to_vector(), t.start - s.start);
        let d = u.perp_dot(v);
        let (p, q) = (w.perp_dot(v) * d.signum(), w.perp_dot(u) * d.signum());
        let is_crossing = d != 0 && (1..d.abs()).contains(&p) && (1..d.abs()).contains(&q);
        match result {
            SegmentIntersection::Disjoint => {
                prop_assert!(shared.is_empty() && !is_crossing);
                prop_assert_eq!(other, result);
            }
            SegmentIntersection::Touching(p) => {
                prop_assert!(!is_crossing);
                prop_assert_eq!(shared.len(), 1);
                prop_assert_eq!(to_f64(Segment::new(shared[0], shared[0])).start, p);
                prop_assert_eq!(other, result);
            }
            SegmentIntersection::Crossing(c) => {
                prop_assert!(is_crossing);
                #[allow(clippy::cast_precision_loss)]
                let expected = to_f64(s).start + to_f64(s).to_vector() * (p as f64 / d.abs() as f64);
                prop_assert!(c.distance(expected) < 1e-14);
            }
            SegmentIntersection::Overlapping(part) => {
                prop_assert!(shared.len() >= 2);
                let ends = [shared[0], shared[shared.len() - 1]].map(|p| to_f64(Segment::new(p, p)).start);
                prop_assert_eq!([part.start, part.end], ends);
                prop_assert_eq!(other, result);
            }
        }
    }

    /// The worst case for rounding.
    #[test]
    fn crossing_of_nearly_parallel_segments(
        (a, b) in (point(1000.0), point(1000.0)),
        shifts in [-30.0..30.0_f64, -30.0..30.0, -30.0..30.0, -30.0..30.0],
        is_flat in any::<bool>(),
    ) {
        let b = if is_flat { Point::new([b.x(), a.y()]) } else { b };
        let [p, q, r, s] = shifts.map(|x| x * f64::EPSILON * 1000.0);
        let t = Segment::new(a + geom_core::Vector::new([p, q]), b + geom_core::Vector::new([r, s]));
        let s = Segment::new(a, b);
        if let Some(SegmentIntersection::Crossing(c)) = segment_intersection(&s, &t) {
            prop_assert!(s.bounding_box().unwrap().covers(&c));
            prop_assert!(t.bounding_box().unwrap().covers(&c));
            prop_assert!(s.distance(c).unwrap() < 1e-11);
        }
    }

    /// Neighbors have their common line in opposite directions.
    #[test]
    fn neighbors_are_clipped_at_the_same_points((a, b) in (point(10.0), point(10.0)), x in -10.0..10.0) {
        let rect = Aabb::from_corners(Point::new([x, -20.0]), Point::new([20.0, 20.0]));
        let clip = |a, b| LineString::new(vec![a, b]).unwrap().clip_by_rect(&rect).unwrap();
        let mut back = clip(b, a);
        for line in &mut back.0 {
            let mut points = line.clone().into_points();
            points.reverse();
            *line = LineString::new(points).unwrap();
        }
        prop_assert_eq!(clip(a, b), back);
    }

    #[test]
    fn triangulation_covers_the_polygon(polygon in prop_oneof![many_holes(), star_with_hole(), polygon()]) {
        let mesh = triangulate(&polygon).unwrap();
        prop_assert!((mesh.area() - polygon.area()).abs() <= 1e-11 * polygon.area());
        // Each hole adds two triangles, and each point one.
        let points: usize = polygon.rings().iter().map(|ring| ring.points().len() - 1).sum();
        prop_assert_eq!(mesh.triangles().len(), points + 2 * polygon.holes().len() - 2);
        prop_assert_eq!(mesh.vertices().len(), points);
        for t in mesh.shapes() {
            prop_assert_eq!(turn(t.points[0], t.points[1], t.points[2]), Orientation::CounterClockwise);
        }
    }

    #[test]
    fn generated_polygons_are_valid(polygon in polygon()) {
        prop_assert_eq!(polygon.validate(), vec![]);
        // A hole that goes out of its polygon crosses it.
        let exterior = polygon.exterior().unwrap();
        let shift = exterior.points()[0] - exterior.points()[1];
        let moved = LinearRing::new(exterior.points().iter().map(|p| *p + shift).collect()).unwrap();
        prop_assert!(!Polygon::new(exterior.clone(), vec![moved]).is_valid());
    }

    /// Rings on a tiny grid: often invalid, and often touching when they are valid.
    #[test]
    fn valid_polygons_on_a_grid_are_handled(
        rings in vec(vec((0..7_i32, 0..7_i32), 3..8), 1..4),
        cut in 0.0..6.0_f64,
    ) {
        let ring = |points: &Vec<(i32, i32)>| {
            let points = points.iter().map(|(x, y)| Point::new([f64::from(*x), f64::from(*y)]));
            LinearRing::from_open(points.collect()).unwrap()
        };
        // Holes are smaller, to be valid more often.
        let holes = rings[1..].iter().map(|points| ring(&points.iter().take(3).copied().collect()));
        let polygon = Polygon::new(ring(&rings[0]), holes.collect());
        let mesh = triangulate(&polygon);
        let cut = if cut > 3.0 { cut.round() } else { cut }; // Often through corners.
        let half = |a, b| Aabb::from_corners(Point::new([a, -9.0]), Point::new([b, 9.0]));
        let parts = [half(-9.0, cut), half(cut, 9.0)].map(|b| polygon.clip_by_rect(&b).unwrap());
        if polygon.is_valid() {
            let area = polygon.area();
            prop_assert!((mesh.unwrap().area() - area).abs() < 1e-12, "{:?}", polygon);
            prop_assert!((parts[0].area() + parts[1].area() - area).abs() < 1e-12, "{:?}", polygon);
            for part in &parts {
                prop_assert_eq!(part.validate(), vec![], "{:?}", part);
            }
        }
    }

    #[test]
    fn clipping_keeps_the_area_and_the_validity(
        polygon in polygon(),
        (u, v) in (point(1.0), point(1.0)),
    ) {
        let around = polygon.bounding_box().unwrap();
        let place = |p: Point2<f64>| {
            let half = around.size() * 0.6;
            around.center() + geom_core::Vector::new([p.x() * half.x(), p.y() * half.y()])
        };
        // Cuts the box of the polygon in nine: the parts make up the whole.
        let middle = Aabb::from_corners(place(u), place(v));
        let far = around.union(&middle);
        let xs = [far.min().x(), middle.min().x(), middle.max().x(), far.max().x()];
        let ys = [far.min().y(), middle.min().y(), middle.max().y(), far.max().y()];
        let mut area = 0.0;
        for (x, y) in (0..3).flat_map(|x| (0..3).map(move |y| (x, y))) {
            let cell = Aabb::from_corners(Point::new([xs[x], ys[y]]), Point::new([xs[x + 1], ys[y + 1]]));
            let parts = polygon.clip_by_rect(&cell).unwrap();
            area += parts.area();
            if let Some(b) = parts.bounding_box() {
                prop_assert!(cell.covers(&b.min()) && cell.covers(&b.max()));
            }
            prop_assert_eq!(parts.validate(), vec![]);
        }
        prop_assert!((area - polygon.area()).abs() <= 1e-10 * polygon.area());
    }

    #[test]
    fn boxes_side_by_side_get_the_same_points(polygon in polygon(), (u, v) in (point(1.0), point(1.0))) {
        let around = polygon.bounding_box().unwrap();
        let far = Aabb::from_corners(
            around.min() - geom_core::Vector::new([1.0, 1.0]),
            around.max() + geom_core::Vector::new([1.0, 1.0]),
        );
        let place = |t: f64, i: usize| {
            let t = t.midpoint(1.0);
            around.min()[i] * (1.0 - t) + around.max()[i] * t
        };
        let sorted = |a: f64, b: f64| (a.min(b), a.max(b));
        let ((x0, x1), (y0, y1)) = (sorted(place(u.x(), 0), place(v.x(), 0)), sorted(place(u.y(), 1), place(v.y(), 1)));
        let xs = [far.min().x(), x0, x1, far.max().x()];
        let ys = [far.min().y(), y0, y1, far.max().y()];
        let originals: Vec<_> = polygon.rings().iter().flat_map(|r| r.points().to_vec()).collect();
        // New points on the common side, except its ends: corners may be in one part only.
        let seam = |i: usize, j: usize, axis: usize, limit: f64| {
            let cell = Aabb::from_corners(Point::new([xs[i], ys[j]]), Point::new([xs[i + 1], ys[j + 1]]));
            let parts = polygon.clip_by_rect(&cell).unwrap();
            let rings = parts.0.iter().flat_map(Polygon::rings);
            let mut points: Vec<_> = rings
                .flat_map(|r| r.points().to_vec())
                .filter(|p| p[axis] == limit && !originals.contains(p) && !cell.corners().contains(p))
                .map(|p| p[1 - axis])
                .collect();
            points.sort_by(f64::total_cmp);
            points.dedup();
            points
        };
        for k in 0..3 {
            for i in 0..2 {
                prop_assert_eq!(seam(i, k, 0, xs[i + 1]), seam(i + 1, k, 0, xs[i + 1]));
                prop_assert_eq!(seam(k, i, 1, ys[i + 1]), seam(k, i + 1, 1, ys[i + 1]));
            }
        }
    }

    #[test]
    fn crossings_do_not_depend_on_the_part_of_the_segment(
        (a, step) in ((-50..50_i32, -50..50_i32), (1..20_i32, -20..20_i32)),
        (i, j, count) in (0..5_i32, 1..5_i32, 1..5_i32),
        t in 0.0..1.0,
    ) {
        // Exactly on one line.
        let at = |k: i32| Point::new([a.0 + k * step.0, a.1 + k * step.1].map(|x| f64::from(x) / 8.0));
        let (whole, part) = ((at(0), at(i + j + count)), (at(i), at(i + j)));
        let x = part.0.x() * (1.0 - t) + part.1.x() * t;
        prop_assume!(part.0.x() < x && x < part.1.x());
        let right = Aabb::from_corners(Point::new([x, -1e3]), Point::new([1e3, 1e3]));
        let start = |a, b| LineString::new(vec![a, b]).unwrap().clip_by_rect(&right).unwrap().0[0].points()[0];
        let end = |a, b| LineString::new(vec![a, b]).unwrap().clip_by_rect(&right).unwrap().0[0].points()[1];
        let expected = start(whole.0, whole.1);
        prop_assert_eq!(start(part.0, part.1), expected);
        prop_assert_eq!(end(part.1, part.0), expected);
        prop_assert!((expected.y() - whole.0.lerp(whole.1, (x - whole.0.x()) / (whole.1.x() - whole.0.x())).y()).abs() < 1e-12);
    }

    #[test]
    fn clipping_lines_keeps_the_length(points in vec(point(10.0), 2..20), (u, v) in (point(8.0), point(8.0))) {
        let line = LineString::new(points).unwrap();
        let x = u.x();
        let half = |a: f64, b: f64| Aabb::from_corners(Point::new([a, -20.0]), Point::new([b, 20.0]));
        let (left, right) = (line.clip_by_rect(&half(-20.0, x)).unwrap(), line.clip_by_rect(&half(x, 20.0)).unwrap());
        prop_assert!((left.length() + right.length() - line.length()).abs() < 1e-11);
        let rect = Aabb::from_corners(u, v);
        for part in &line.clip_by_rect(&rect).unwrap().0 {
            for s in part.segments() {
                prop_assert!(rect.covers(&s.start) && rect.covers(&s.end));
                prop_assert!(line.distance(s.start.midpoint(s.end)).unwrap() < 1e-12);
            }
        }
    }

    #[test]
    fn simplified_lines_stay_close(points in vec(point(10.0), 2..40), tolerance in 0.0..5.0) {
        let line = LineString::new(points).unwrap();
        let simple = line.simplify(tolerance);
        for p in line.points() {
            prop_assert!(simple.distance(*p).unwrap() <= tolerance + 1e-12);
        }
        let by_area = line.simplify_by_area(tolerance);
        let ends = |l: &LineString<f64>| (l.points()[0], l.points()[l.points().len() - 1]);
        prop_assert_eq!(ends(&simple), ends(&line));
        prop_assert_eq!(ends(&by_area), ends(&line));
        for w in by_area.points().windows(3) {
            prop_assert!(geom_core::Triangle::new(w[0], w[1], w[2]).area() >= tolerance - 1e-12);
        }
    }

    #[test]
    fn simplified_polygons_are_polygons((_, polygon) in star(), tolerance in 0.0..20.0) {
        for simple in [polygon.simplify(tolerance), polygon.simplify_by_area(tolerance)] {
            prop_assert!(simple.rings().iter().all(|ring| ring.points().len() >= 4));
        }
    }

    #[test]
    fn distances_between_lists(a in vec(point(10.0), 1..15), b in vec(point(10.0), 1..15)) {
        let (h, f) = (hausdorff_distance(&a, &b).unwrap(), frechet_distance(&a, &b).unwrap());
        prop_assert!(h <= f);
        prop_assert!(f >= a[0].distance(b[0]).max(a[a.len() - 1].distance(b[b.len() - 1])));
        prop_assert_eq!(hausdorff_distance(&b, &a), Some(h));
        prop_assert_eq!(frechet_distance(&b, &a), Some(f));
        prop_assert_eq!(f, frechet_by_recursion(&a, &b));
    }
}

/// The definition, without keeping intermediate results.
fn frechet_by_recursion(a: &[Point2<f64>], b: &[Point2<f64>]) -> f64 {
    // Same definition on a table of all pairs, filled by value iteration.
    let mut table = vec![vec![f64::INFINITY; b.len()]; a.len()];
    table[0][0] = a[0].distance(b[0]);
    for _ in 0..a.len() + b.len() {
        for i in 0..a.len() {
            for j in 0..b.len() {
                for (k, l) in [
                    (i.max(1) - 1, j),
                    (i, j.max(1) - 1),
                    (i.max(1) - 1, j.max(1) - 1),
                ] {
                    table[i][j] = table[i][j].min(table[k][l].max(a[i].distance(b[j])));
                }
            }
        }
    }
    table[a.len() - 1][b.len() - 1]
}
