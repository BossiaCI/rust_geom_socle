// SPDX-License-Identifier: MIT OR Apache-2.0
//! Exit criterion of milestone J6: every circle is empty, according to the exact predicate,
//! for 10⁴ sets of points, aligned and cocircular ones included.
#![allow(clippy::float_cmp, clippy::unwrap_used)] // Test code.

use std::collections::{HashMap, HashSet};

use geom_algo::{
    Delaunay, Error, PrecisionModel, SidePoints, Validate, convex_hull, split_at_intersections,
    triangulate, triangulate_delaunay, voronoi_cells,
};
use geom_core::num::{CircleSide, ExactPredicates, Orientation, incircle, orient2d};
use geom_core::{Aabb, Area, Contains, LinearRing, Point, Point2, Polygon, Segment};
use geom_testkit::{many_holes, point, polygon, star_with_hole};
use proptest::collection::vec;
use proptest::prelude::*;

fn turn<T: ExactPredicates>(a: Point2<T>, b: Point2<T>, c: Point2<T>) -> Orientation {
    orient2d(a.to_array(), b.to_array(), c.to_array()).unwrap()
}

/// Points anywhere, on a small grid, nearly on a line, or on circles: many are repeated,
/// aligned or cocircular.
fn cloud() -> impl Strategy<Value = Vec<Point2<f64>>> {
    let grid = || (0..6_i32, 0..6_i32).prop_map(|(x, y)| Point::new([x, y].map(f64::from)));
    let line = (point(10.0), point(10.0), vec(0.0..1.0, 0..30))
        .prop_map(|(a, b, t)| t.into_iter().map(|t| a.lerp(b, t)).collect());
    // Every point of integer coordinates on circles of radius 5 and 25.
    let circle = vec((any::<[bool; 3]>(), 0..7_usize), 0..30).prop_map(|points| {
        let places = [[5, 0], [3, 4], [0, 5], [25, 0], [7, 24], [15, 20], [0, 0]];
        let place = |([swap, left, down], i): ([bool; 3], usize)| {
            let [x, y]: [i32; 2] = places[i];
            let [x, y] = if swap { [y, x] } else { [x, y] };
            Point::new([if left { -x } else { x }, if down { -y } else { y }].map(f64::from))
        };
        points.into_iter().map(place).collect()
    });
    prop_oneof![vec(point(10.0), 0..60), vec(grid(), 0..60), line, circle]
}

/// Triangles around each directed side, after checking that they cover the hull once.
fn check_triangles<T: ExactPredicates>(
    triangulation: &Delaunay<T>,
) -> Result<HashMap<[u32; 2], u32>, TestCaseError> {
    let points = triangulation.points();
    let distinct = |v: u32| points.iter().position(|p| *p == points[v as usize]);
    let mut apex = HashMap::new();
    for [a, b, c] in triangulation.triangles() {
        let [p, q, r] = [a, b, c].map(|v| points[v as usize]);
        prop_assert_eq!(turn(p, q, r), Orientation::CounterClockwise);
        for (side, opposite) in [([a, b], c), ([b, c], a), ([c, a], b)] {
            prop_assert_eq!(distinct(side[0]), Some(side[0] as usize));
            prop_assert_eq!(apex.insert(side, opposite), None);
        }
    }
    // Sides with nothing on their other side are those of the hull.
    let outer: HashSet<_> = apex
        .keys()
        .filter(|[a, b]| !apex.contains_key(&[*b, *a]))
        .collect();
    let hull: Vec<u32> = triangulation.hull().collect();
    let expected = convex_hull(points, SidePoints::Include).unwrap();
    let is_flat = expected
        .iter()
        .all(|p| turn(expected[0], expected[expected.len() - 1], *p) == Orientation::Collinear);
    if is_flat {
        prop_assert!(hull.is_empty() && apex.is_empty());
        return Ok(apex);
    }
    prop_assert_eq!(hull.len(), expected.len());
    prop_assert_eq!(outer.len(), hull.len());
    let start = hull
        .iter()
        .position(|v| points[*v as usize] == expected[0])
        .unwrap();
    for (i, p) in expected.iter().enumerate() {
        let side = [i, i + 1].map(|i| hull[(start + i) % hull.len()]);
        prop_assert_eq!(points[side[0] as usize], *p);
        prop_assert!(outer.contains(&side));
    }
    // Euler: all distinct points are used.
    let count = (0..points.len())
        .filter(|v| distinct(u32::try_from(*v).unwrap()) == Some(*v))
        .count();
    prop_assert_eq!(apex.len() / 3, 2 * count - 2 - hull.len());
    prop_assert_eq!(triangulation.edges().count(), (apex.len() + hull.len()) / 2);
    Ok(apex)
}

fn is_in_circle<T: ExactPredicates>(
    points: &[Point2<T>],
    [a, b, c]: [u32; 3],
    p: Point2<T>,
) -> bool {
    let [a, b, c] = [a, b, c].map(|v| points[v as usize].to_array());
    incircle(a, b, c, p.to_array()).unwrap() == CircleSide::Inside
}

/// Segments between points, cut where they cross: points, and edges between their positions.
fn network(segments: &[Segment<f64>], others: &[Point2<f64>]) -> (Vec<Point2<f64>>, Vec<[u32; 2]>) {
    let parts = split_at_intersections(segments, PrecisionModel::Floating).unwrap();
    let mut points = others.to_vec();
    let mut edges = Vec::new();
    for part in parts {
        edges.push([part.segment.start, part.segment.end].map(|p| {
            points.push(p);
            u32::try_from(points.len() - 1).unwrap()
        }));
    }
    (points, edges)
}

proptest! {
    #[test]
    fn circles_are_empty(points in cloud()) {
        let triangulation = Delaunay::new(points.clone()).unwrap();
        check_triangles(&triangulation)?;
        for t in triangulation.triangles() {
            prop_assert!(!points.iter().any(|p| is_in_circle(&points, t, *p)), "{:?}", t);
        }
        let mesh = triangulation.to_mesh();
        prop_assert_eq!(mesh.vertices(), &points[..]);
    }

    #[test]
    fn circles_of_integers_are_empty(points in vec([0..9_i64, 0..9_i64], 0..60), shift in 0..1_i64 << 52) {
        let points: Vec<_> = points.iter().map(|p| Point::new(p.map(|x| x + shift))).collect();
        let triangulation = Delaunay::new(points.clone()).unwrap();
        check_triangles(&triangulation)?;
        for t in triangulation.triangles() {
            prop_assert!(!points.iter().any(|p| is_in_circle(&points, t, *p)));
        }
    }

    /// Two triangles side by side must have empty circles, unless their side is imposed: the
    /// whole is then a constrained Delaunay triangulation.
    #[test]
    fn imposed_edges_are_there(
        ends in prop_oneof![
            vec((point(10.0), point(10.0)), 0..12),
            vec(([0..6_i32, 0..6_i32], [0..6_i32, 0..6_i32]), 0..12).prop_map(|s| {
                let place = |p: [i32; 2]| Point::new(p.map(f64::from));
                s.into_iter().map(|(a, b)| (place(a), place(b))).collect()
            }),
        ],
        others in cloud(),
    ) {
        let segments: Vec<_> = ends.into_iter().map(|(a, b)| Segment::new(a, b)).collect();
        let (points, edges) = network(&segments, &others);
        let triangulation = Delaunay::with_edges(points.clone(), &edges).unwrap();
        let apex = check_triangles(&triangulation)?;
        let imposed: HashSet<_> = triangulation.edges().filter(|e| e.1).map(|e| e.0).collect();
        for (side, c) in &apex {
            if let Some(d) = apex.get(&[side[1], side[0]])
                && !imposed.contains(&[side[0].min(side[1]), side[0].max(side[1])])
            {
                prop_assert!(!is_in_circle(&points, [side[0], side[1], *c], points[*d as usize]));
            }
        }
        if !apex.is_empty() {
            // Each imposed edge is exactly the parts that lie on it, and nothing else is.
            let is_on = |p: Point2<f64>, [a, b]: [u32; 2]| {
                Segment::new(points[a as usize], points[b as usize]).covers(&p)
            };
            for edge in &imposed {
                prop_assert!(edges.iter().any(|e| edge.iter().all(|v| is_on(points[*v as usize], *e))));
            }
            for e in &edges {
                let mut on: Vec<_> = points.iter().copied().filter(|p| is_on(*p, *e)).collect();
                on.sort_by(|p, q| p.to_array().partial_cmp(&q.to_array()).unwrap());
                on.dedup();
                for pair in on.windows(2) {
                    let is_there = imposed.iter().any(|f| {
                        let f = f.map(|v| points[v as usize]);
                        f == [pair[0], pair[1]] || f == [pair[1], pair[0]]
                    });
                    prop_assert!(is_there);
                }
            }
        }
    }

    /// Edges that cross many triangles, from one point to others in all directions.
    #[test]
    fn long_imposed_edges(
        others in vec(prop_oneof![point(1.0), point(10.0)], 20..80),
        ends in vec(0..20_u32, 1..6),
    ) {
        let edges: Vec<_> = ends.iter().map(|v| [0, *v]).collect();
        let triangulation = Delaunay::with_edges(others.clone(), &edges).unwrap();
        check_triangles(&triangulation)?;
        for v in ends.iter().filter(|v| **v != 0) {
            prop_assert!(triangulation.edges().any(|e| e == ([0, *v], true)));
        }
    }

    /// The same triangles as ear clipping, up to their choice.
    #[test]
    fn polygons_are_covered(polygon in prop_oneof![many_holes(), star_with_hole(), polygon()]) {
        let [ears, mesh] = [triangulate(&polygon).unwrap(), triangulate_delaunay(&polygon).unwrap()];
        prop_assert!((mesh.area() - polygon.area()).abs() <= 1e-11 * polygon.area());
        prop_assert_eq!(mesh.triangles().len(), ears.triangles().len());
        prop_assert_eq!(mesh.vertices(), ears.vertices());
        for t in mesh.shapes() {
            prop_assert_eq!(turn(t.points[0], t.points[1], t.points[2]), Orientation::CounterClockwise);
            let [a, b, c] = t.points;
            prop_assert!(polygon.contains(&(a + ((b - a) + (c - a)) / 3.0)));
        }
    }

    /// Rings on a tiny grid: often invalid, and often touching when they are valid.
    #[test]
    fn polygons_on_a_grid_are_covered(rings in vec(vec([0..7_i32, 0..7_i32], 3..8), 1..4)) {
        let ring = |points: &[[i32; 2]]| {
            let points = points.iter().map(|p| Point::new(p.map(f64::from)));
            LinearRing::from_open(points.collect()).unwrap()
        };
        let holes = rings[1..].iter().map(|points| ring(&points[..3]));
        let polygon = Polygon::new(ring(&rings[0]), holes.collect());
        let mesh = triangulate_delaunay(&polygon);
        if polygon.is_valid() {
            prop_assert!((mesh.unwrap().area() - polygon.area()).abs() < 1e-12, "{:?}", polygon);
        }
    }

    #[test]
    fn voronoi_cells_share_the_box(
        points in cloud(),
        corners in (point(12.0), point(12.0)),
        places in vec((0.0..1.0, 0.0..1.0), 20),
        is_far in any::<bool>(),
    ) {
        // As for projected coordinates, in meters.
        let shift = geom_core::Vector::new(if is_far { [5e5, 9e6] } else { [0.0; 2] });
        let precision = if is_far { 1e-6 } else { 1e-9 };
        let points: Vec<_> = points.iter().map(|p| *p + shift).collect();
        let area = Aabb::from_corners(corners.0 + shift, corners.1 + shift);
        let cells = voronoi_cells(&points, &area).unwrap();
        prop_assert_eq!(cells.len(), points.len());
        if points.is_empty() {
            return Ok(());
        }
        let total: f64 = cells.iter().map(Area::area).sum();
        prop_assert!((total - area.area()).abs() <= precision * (1.0 + area.area()), "{total} {}", area.area());
        for (i, (p, cell)) in points.iter().zip(&cells).enumerate() {
            prop_assert_eq!(cell.validate(), vec![]);
            if points[..i].contains(p) {
                prop_assert!(cell.exterior().is_none());
            }
        }
        for (u, v) in places {
            let q = area.min() + geom_core::Vector::new([area.size().x() * u, area.size().y() * v]);
            let nearest = points.iter().map(|p| p.distance(q)).fold(f64::INFINITY, f64::min);
            for (p, cell) in points.iter().zip(&cells) {
                if cell.covers(&q) {
                    prop_assert!(p.distance(q) <= nearest + precision);
                }
            }
        }
    }
}

#[test]
fn edges_that_are_refused() {
    let points = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]
        .map(Point::new)
        .to_vec();
    let with = |edges: &[[u32; 2]]| Delaunay::with_edges(points.clone(), edges).err();
    assert_eq!(with(&[[0, 2], [1, 3]]), Some(Error::CrossingEdges));
    assert_eq!(with(&[[0, 4]]), Some(Error::InvalidIndex));
    assert_eq!(with(&[[0, 2], [2, 0], [1, 1]]), None);
    let nan = vec![Point::new([f64::NAN, 0.0])];
    assert_eq!(Delaunay::new(nan).err(), Some(Error::OutsideDomain));
    let bow = [[0.0, 0.0], [2.0, 2.0], [2.0, 0.0], [0.0, 2.0]].map(Point::new);
    let bow = Polygon::new(LinearRing::from_open(bow.to_vec()).unwrap(), vec![]);
    assert_eq!(triangulate_delaunay(&bow), Err(Error::InvalidPolygon));
}

/// Cells of a grid of points are squares, whose corners are shared exactly.
#[test]
fn voronoi_cells_of_a_grid() {
    let points: Vec<_> = (0..25)
        .map(|i| Point::new([i % 5, i / 5].map(f64::from)))
        .collect();
    let area = Aabb::from_corners(Point::new([-0.5, -0.5]), Point::new([4.5, 4.5]));
    for (p, cell) in points.iter().zip(voronoi_cells(&points, &area).unwrap()) {
        let half = geom_core::Vector::new([0.5, 0.5]);
        let square = Aabb::from_corners(*p - half, *p + half);
        let mut corners = cell.exterior().unwrap().points()[1..].to_vec();
        assert_eq!((corners.len(), cell.area()), (4, 1.0));
        corners.retain(|c| !square.corners().contains(c));
        assert_eq!(corners, []);
    }
}

/// All points are on one circle: the cells meet at its center, computed only once.
#[test]
fn voronoi_cells_of_a_circle() {
    let place = |p: [i32; 2]| Point::new([p[0] + 3, p[1] - 8].map(f64::from));
    let on_circle = [
        [25, 0],
        [24, 7],
        [20, 15],
        [7, 24],
        [0, 25],
        [-15, 20],
        [-24, 7],
        [-20, -15],
        [-7, -24],
        [15, -20],
    ];
    let points = on_circle.map(place);
    let area = Aabb::from_corners(Point::new([-40.0, -40.0]), Point::new([40.0, 40.0]));
    let cells = voronoi_cells(&points, &area).unwrap();
    let corners = |cell: &Polygon<f64>| cell.exterior().unwrap().points()[1..].to_vec();
    let inner: HashSet<_> = cells
        .iter()
        .flat_map(corners)
        .filter(|p| p.x().abs() < 40.0 && p.y().abs() < 40.0)
        .map(|p| p.to_array().map(f64::to_bits))
        .collect();
    assert_eq!(inner.len(), 1);
}

#[test]
fn imposed_edges_without_triangles() {
    let points = [[0, 0], [1, 1], [2, 2]].map(Point::new).to_vec();
    let triangulation = Delaunay::with_edges(points, &[[0, 2]]).unwrap();
    assert_eq!(
        (
            triangulation.triangles().count(),
            triangulation.edges().count()
        ),
        (0, 0)
    );
}

/// NaN has no order: it must not reach the sort, which may panic.
#[test]
fn polygon_with_nan() {
    let n = f64::NAN;
    let x = [
        10.0, 20.0, 22.0, 25.0, n, 22.0, 19.0, 6.0, 13.0, 23.0, 17.0, 11.0, 22.0, 5.0, 12.0, 38.0,
        n, 31.0, 15.0, n, 10.0,
    ];
    let ring = LinearRing::new(x.map(|x| Point::new([x, 0.0])).to_vec()).unwrap();
    let polygon = Polygon::new(ring, vec![]);
    assert_eq!(triangulate_delaunay(&polygon), Err(Error::OutsideDomain));
}

/// The distances from the corners of the box are equal once rounded.
#[test]
fn voronoi_cells_far_from_the_box() {
    let sites = [[0.0_f32, 0.0], [1.0, 0.0]].map(Point::new);
    let area = Aabb::from_corners(Point::new([1.0, 8192.0]), Point::new([2.0, 8193.0]));
    let cells = voronoi_cells(&sites, &area).unwrap();
    assert_eq!([cells[0].area(), cells[1].area()], [0.0, 1.0]);

    let sites = [[-1.0, 0.0], [1.0, 0.0]].map(Point::new);
    let tiny = 2_f64.powi(-60);
    let area = Aabb::from_corners(Point::new([tiny, 0.0]), Point::new([2.0 * tiny, 1.0]));
    let cells = voronoi_cells(&sites, &area).unwrap();
    assert_eq!([cells[0].area(), cells[1].area()], [0.0, tiny]);
}

/// The difference of the coordinates is beyond the largest `f32`.
#[test]
fn voronoi_cells_of_huge_numbers() {
    let sites = [[-3e38_f32, 0.0], [3e38, 0.0]].map(Point::new);
    let area = Aabb::from_corners(Point::new([-3e38, -0.25]), Point::new([3e38, 0.25]));
    let cells = voronoi_cells(&sites, &area).unwrap();
    for (cell, side) in cells.iter().zip([-3e38, 3e38]) {
        let mut corners = cell.exterior().unwrap().points()[1..].to_vec();
        corners.sort_by(|p, q| p.to_array().partial_cmp(&q.to_array()).unwrap());
        let mut expected = [[0.0, -0.25], [0.0, 0.25], [side, -0.25], [side, 0.25]].map(Point::new);
        expected.sort_by(|p, q| p.to_array().partial_cmp(&q.to_array()).unwrap());
        assert_eq!(corners, expected);
    }
}

/// The center of the circle of three points nearly on a line, inside a huge box.
#[test]
fn voronoi_center_of_a_flat_triangle() {
    let sites = [[0.0, 0.0], [1.0, 3.0], [5.0, 15.000_000_000_000_002]].map(Point::new);
    let area = Aabb::from_corners(Point::new([-1e18, -1e18]), Point::new([1e18, 1e18]));
    let cells = voronoi_cells(&sites, &area).unwrap();
    let center = Point::new([-1.688_85e17, 5.629_50e16]);
    for cell in cells {
        let corners = cell.exterior().unwrap().points().to_vec();
        assert!(
            corners.iter().any(|p| p.distance(center) < 1e13),
            "{corners:?}"
        );
    }
}
