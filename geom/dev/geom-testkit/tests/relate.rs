// SPDX-License-Identifier: MIT OR Apache-2.0
//! Topological relations: exact results on a board, and the JTS test suite.
#![allow(clippy::unwrap_used)] // Test code.

use geom_algo::{
    BooleanOps, Error, IntersectionMatrix, PrecisionModel, Relate, Validate, union_all,
};
use geom_core::num::{Orientation, orient2d};
use geom_core::{
    Aabb, Area, Contains, Geometry, LineString, LinearRing, Location, MultiLineString, MultiPoint,
    MultiPolygon, Point, Polygon, Vector,
};
use geom_testkit::{jts, polygon};
use proptest::prelude::*;

// --- Board --------------------------------------------------------------------------------

/// Number of cells on a side of the board.
const SIZE: usize = 4;
/// Points, sides and cells of the board: those with two even, one even, or no even coordinate.
const PLACES: usize = 2 * SIZE + 1;

/// What is in a geometry among the points, sides and cells of the board.
type Board = [[bool; PLACES]; PLACES];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Points,
    /// One line per side, or per straight group of them.
    Lines {
        are_joined: bool,
    },
    Surface,
}

fn kind() -> impl Strategy<Value = Kind> {
    prop_oneof![
        1 => Just(Kind::Points),
        4 => any::<bool>().prop_map(|are_joined| Kind::Lines { are_joined }),
        4 => Just(Kind::Surface),
    ]
}

/// Geometry of a board: the chosen places of the dimension of this kind.
fn to_geometry(board: &Board, kind: Kind) -> Geometry<f64> {
    let at = |i: usize, j: usize| Point::new([i, j].map(|x| f64::from(u8::try_from(x).unwrap())));
    let all = || (0..PLACES).flat_map(|i| (0..PLACES).map(move |j| (i, j)));
    let chosen =
        |dimension: usize| all().filter(move |(i, j)| i % 2 + j % 2 == dimension && board[*i][*j]);
    match kind {
        Kind::Points => MultiPoint(chosen(0).map(|(i, j)| at(i, j)).collect()).into(),
        Kind::Surface => {
            let cell = |(i, j)| {
                let corner = at(i - 1, j - 1);
                Polygon::from(Aabb::from_corners(corner, corner + Vector::new([2.0, 2.0])))
            };
            let cells: Vec<_> = chosen(2).map(cell).collect();
            union_all(&cells, PrecisionModel::Floating).unwrap().into()
        }
        Kind::Lines { are_joined } => {
            let mut lines: Vec<LineString<f64>> = Vec::new();
            for is_vertical in [false, true] {
                for j in (0..PLACES).step_by(2) {
                    let place = |i: usize| if is_vertical { (j, i) } else { (i, j) };
                    let is_chosen = |i: usize| board[place(i).0][place(i).1];
                    let mut i = 1;
                    while i < PLACES {
                        let start = i - 1;
                        while i < PLACES && is_chosen(i) && (are_joined || i == start + 1) {
                            i += 2;
                        }
                        let end = i - 1;
                        if end > start {
                            let ends = [start, end].map(|i| at(place(i).0, place(i).1));
                            lines.push(LineString::new(ends.to_vec()).unwrap());
                        } else {
                            i += 2;
                        }
                    }
                }
            }
            MultiLineString(lines).into()
        }
    }
}

/// Location of a place of the board in a geometry, by counting.
fn locate(board: &Board, kind: Kind, (i, j): (usize, usize)) -> Location {
    let dimension = i % 2 + j % 2;
    // Chosen places of a dimension around this one.
    let count = |of: usize| {
        let near = |x: usize| x.saturating_sub(1)..=(x + 1).min(PLACES - 1);
        let around = near(i).flat_map(|i| near(j).map(move |j| (i, j)));
        around
            .filter(|(k, l)| k % 2 + l % 2 == of && board[*k][*l])
            .filter(|(k, l)| of != 1 || dimension != 0 || *k == i || *l == j)
            .count()
    };
    match kind {
        Kind::Points if dimension == 0 && board[i][j] => Location::Inside,
        Kind::Lines { .. } if dimension == 1 && board[i][j] => Location::Inside,
        Kind::Lines { .. } if dimension == 0 => match count(1) {
            0 => Location::Outside,
            n if n % 2 == 0 => Location::Inside,
            _ => Location::Boundary,
        },
        Kind::Surface => {
            let all = [4, 2, 1][dimension];
            let is_cell = dimension == 2;
            match count(2) {
                _ if is_cell && board[i][j] => Location::Inside,
                _ if is_cell => Location::Outside,
                0 => Location::Outside,
                n if n == all => Location::Inside,
                _ => Location::Boundary,
            }
        }
        _ => Location::Outside,
    }
}

/// Lines, or a triangle, between the points of a small grid.
fn on_grid() -> impl Strategy<Value = Geometry<f64>> {
    let point = || [0_u8..7, 0_u8..7].prop_map(|c| Point::new(c.map(f64::from)));
    let line = prop::collection::vec(point(), 2..5).prop_map(|p| LineString::new(p).unwrap());
    let lines = prop::collection::vec(line, 1..4).prop_map(|l| MultiLineString(l).into());
    let triangle = [point(), point(), point()]
        .prop_filter("flat", |[a, b, c]| {
            orient2d(a.to_array(), b.to_array(), c.to_array()) != Some(Orientation::Collinear)
        })
        .prop_map(|[a, b, c]| {
            Polygon::new(LinearRing::new(vec![a, b, c, a]).unwrap(), vec![]).into()
        });
    prop_oneof![lines, triangle]
}

/// Same geometry, with a point wherever an edge meets the grid.
fn refined(geometry: &Geometry<f64>) -> Geometry<f64> {
    let refine = |points: &[Point<f64, 2>]| {
        let mut result = vec![points[0]];
        for pair in points.windows(2) {
            let way = pair[1] - pair[0];
            for i in 1..=60 {
                // Differences are at most 6, whose divisors all divide 60.
                let [x, y] = [way.x(), way.y()].map(|d| d * f64::from(i));
                if x % 60.0 == 0.0 && y % 60.0 == 0.0 {
                    result.push(pair[0] + Vector::new([x / 60.0, y / 60.0]));
                }
            }
        }
        result
    };
    match geometry {
        Geometry::MultiLineString(g) => {
            let lines =
                g.0.iter()
                    .map(|l| LineString::new(refine(l.points())).unwrap());
            MultiLineString(lines.collect()).into()
        }
        Geometry::Polygon(g) => {
            let ring = refine(g.exterior().unwrap().points());
            Polygon::new(LinearRing::new(ring).unwrap(), vec![]).into()
        }
        _ => geometry.clone(),
    }
}

proptest! {
    #[test]
    fn relations_on_a_board_are_exact(
        (a, b) in (any::<Board>(), any::<Board>()),
        (kind_a, kind_b) in (kind(), kind()),
        mode in 0..6,
    ) {
        // Independent geometries are rarely equal, or one in the other.
        let b: Board = core::array::from_fn(|i| core::array::from_fn(|j| match mode {
            0 | 1 => b[i][j],
            2 => a[i][j],
            3 => a[i][j] && b[i][j],
            4 => a[i][j] || b[i][j],
            _ => !a[i][j],
        }));
        let mut expected = [[None; 3]; 3];
        let rank = |l| [Location::Inside, Location::Boundary, Location::Outside].iter().position(|m| *m == l).unwrap();
        for i in 0..PLACES {
            for j in 0..PLACES {
                let (in_a, in_b) = (locate(&a, kind_a, (i, j)), locate(&b, kind_b, (i, j)));
                let cell: &mut Option<usize> = &mut expected[rank(in_a)][rank(in_b)];
                *cell = (*cell).max(Some(i % 2 + j % 2));
            }
        }
        expected[2][2] = Some(2);
        let text: String = expected.as_flattened().iter()
            .map(|cell| cell.map_or("F".into(), |dimension| dimension.to_string()))
            .collect();
        let (a, b) = (to_geometry(&a, kind_a), to_geometry(&b, kind_b));
        let relation = a.relate(&b).unwrap();
        prop_assert_eq!(relation.to_string(), text);
        prop_assert!(relation.matches(&relation.to_string()));
        prop_assert_eq!(b.relate(&a).unwrap(), relation.transposed());
    }

    /// With points added wherever edges may cross at the end of another one.
    #[test]
    fn added_points_change_nothing(a in on_grid(), b in on_grid()) {
        let relation = a.relate(&b).unwrap();
        prop_assert_eq!(relation, refined(&a).relate(&refined(&b)).unwrap());
        prop_assert_eq!(relation.transposed(), b.relate(&a).unwrap());
    }

    #[test]
    fn relations_agree_with_boolean_operations(a in polygon(), b in polygon(), t in 0.0..1.0) {
        // Moved towards the first one: most of them meet.
        let centers = [&a, &b].map(|p| p.exterior().unwrap().points()[0]);
        let shift = (centers[0] - centers[1]) * (0.9 + 0.1 * t);
        let moved = |ring: &LinearRing<f64>| {
            LinearRing::new(ring.points().iter().map(|p| *p + shift).collect()).unwrap()
        };
        let b = Polygon::new(moved(b.exterior().unwrap()), b.holes().iter().map(moved).collect());
        let relation = a.relate(&b).unwrap();
        let common = a.intersection(&b).unwrap().area();
        prop_assert_eq!(relation.get(Location::Inside, Location::Inside).is_some(), common > 0.0);
        prop_assert_eq!(relation.is_contains(), (common - b.area()).abs() < 1e-9 && b.difference(&a).unwrap().0.is_empty());
        prop_assert!(a.relate(&a).unwrap().is_equal_topo());
        prop_assert_eq!(a.relate(&a).unwrap().to_string(), "2FFF1FFF2");
    }
}

// --- JTS ----------------------------------------------------------------------------------

/// Whether the polygons of a collection are valid together, as `relate` requires. JTS accepts
/// those that share sides or overlap, and takes their union.
fn is_valid_together(geometry: &Geometry<f64>) -> bool {
    fn polygons(geometry: &Geometry<f64>) -> Vec<Polygon<f64>> {
        match geometry {
            Geometry::Polygon(g) => vec![g.clone()],
            Geometry::MultiPolygon(g) => g.0.clone(),
            Geometry::GeometryCollection(g) => g.0.iter().flat_map(polygons).collect(),
            _ => vec![],
        }
    }
    !matches!(geometry, Geometry::GeometryCollection(_))
        || MultiPolygon(polygons(geometry)).is_valid()
}

/// Whether a geometry has lines and polygons, which `relate` refuses.
fn is_mixed(geometry: &Geometry<f64>) -> bool {
    /// Whether it has lines, and polygons. A line with a single place is a point.
    fn parts(geometry: &Geometry<f64>) -> [bool; 2] {
        let is_line = |g: &LineString<f64>| g.points().iter().any(|p| *p != g.points()[0]);
        match geometry {
            Geometry::LineString(g) => [is_line(g), false],
            Geometry::MultiLineString(g) => [g.0.iter().any(is_line), false],
            Geometry::Polygon(g) => [false, g.exterior().is_some()],
            Geometry::MultiPolygon(g) => [false, g.0.iter().any(|g| g.exterior().is_some())],
            Geometry::GeometryCollection(g) => {
                let all = g.0.iter().map(parts);
                all.fold([false; 2], |[a, b], [c, d]| [a | c, b | d])
            }
            _ => [false; 2],
        }
    }
    parts(geometry) == [true; 2]
}

/// Cases where the result of JTS is not ours, and why.
const KNOWN: [(&str, &str); 2] = [
    (
        "Point is on boundary of polygon",
        "0.95 + 0.05 is less than 1 with the exact values of these two numbers: the point is inside",
    ),
    (
        "P/L-2: a point and a zero-length line",
        "such a line is a point for us, and so equal to it",
    ),
];

#[test]
fn relations_of_jts() {
    type Predicate = fn(&IntersectionMatrix) -> bool;
    let names: [(&str, Predicate); 10] = [
        ("intersects", IntersectionMatrix::is_intersects),
        ("disjoint", IntersectionMatrix::is_disjoint),
        ("touches", IntersectionMatrix::is_touches),
        ("crosses", IntersectionMatrix::is_crosses),
        ("overlaps", IntersectionMatrix::is_overlaps),
        ("contains", IntersectionMatrix::is_contains),
        ("within", IntersectionMatrix::is_within),
        ("covers", IntersectionMatrix::is_covers),
        ("coveredBy", IntersectionMatrix::is_covered_by),
        ("equalsTopo", IntersectionMatrix::is_equal_topo),
    ];
    let folders = ["general", "misc", "robust", "validate"];
    let files: Vec<_> = folders.iter().flat_map(|name| jts::files(name)).collect();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let (mut count, mut known, mut mixed, mut invalid, mut unsupported) = (0, 0, 0, 0, 0);
    let mut failures = Vec::new();
    for (name, predicate) in names
        .into_iter()
        .map(|(name, f)| (name, Some(f)))
        .chain([("relate", None)])
    {
        let Some(cases) = jts::cases(&files, name) else {
            eprintln!("skipped: run scripts/fetch-data jts");
            return;
        };
        for case in cases {
            let b = case.b.as_deref().and_then(jts::read);
            let (Some(a), Some(b)) = (jts::read(&case.a), b) else {
                unsupported += 1;
                continue;
            };
            if !is_valid_together(&a) || !is_valid_together(&b) {
                invalid += 1;
                continue;
            }
            if is_mixed(&a) || is_mixed(&b) {
                assert_eq!(a.relate(&b), Err(Error::MixedCollection), "{}", case.name);
                mixed += 1;
                continue;
            }
            let relation = a.relate(&b);
            let relation = relation.unwrap_or_else(|e| panic!("{e}: {}", case.name));
            let pattern = case.parameter.as_deref().unwrap_or_default();
            let actual = predicate.map_or_else(|| relation.matches(pattern), |f| f(&relation));
            count += 1;
            let is_known = KNOWN.iter().any(|(text, _)| case.name.contains(text));
            if is_known && actual.to_string() != case.expected {
                known += 1;
            } else if actual.to_string() != case.expected {
                failures.push(format!(
                    "{} {name} {pattern}: {relation}, expected {}\n  {:.200}\n  {:.200}",
                    case.name,
                    case.expected,
                    case.a,
                    case.b.unwrap_or_default()
                ));
            }
        }
    }
    println!(
        "{count} cases, {} failures, {known} known differences, {mixed} mixed, {invalid} invalid, {unsupported} not supported",
        failures.len()
    );
    failures.iter().for_each(|f| println!("{f}"));
    assert!(count > 5000);
    assert_eq!(known, KNOWN.len());
    assert!(failures.is_empty());
}

/// The line crosses two sides exactly where they touch each other.
#[test]
fn crossing_where_a_hole_touches_the_outline() {
    let ring = |points: &[[f64; 2]]| {
        LinearRing::new(points.iter().map(|p| Point::new(*p)).collect()).unwrap()
    };
    let outline = ring(&[[0.0, 0.0], [8.0, 0.0], [8.0, 8.0], [0.0, 8.0], [0.0, 0.0]]);
    let hole = ring(&[[0.0, 4.0], [4.0, 2.0], [4.0, 6.0], [0.0, 4.0]]);
    let polygon = Polygon::new(outline, vec![hole]);
    let line = LineString::new([[-2.0, 4.0], [2.0, 4.0]].map(Point::new).to_vec()).unwrap();
    let relation = polygon.relate(&line).unwrap();
    assert_eq!(relation.to_string(), "FF20F1102");
    assert!(relation.is_touches());
}

#[test]
fn surfaces_and_lines_do_not_mix() {
    let square = Polygon::from(Aabb::from_corners(
        Point::new([0.0, 0.0]),
        Point::new([1.0, 1.0]),
    ));
    let line = LineString::new(vec![Point::new([0.0, 0.0]), Point::new([2.0, 2.0])]).unwrap();
    let mixed = geom_core::GeometryCollection(vec![square.clone().into(), line.into()]);
    assert_eq!(square.relate(&mixed), Err(Error::MixedCollection));
    let nan = Point::new([f64::NAN, 0.0]);
    assert_eq!(square.relate(&nan), Err(Error::OutsideDomain));
    let empty = MultiPolygon::<f64>(vec![]);
    assert_eq!(square.relate(&empty).unwrap().to_string(), "FF2FF1FF2");
}

/// Nested lines that share many points, crossed by others at some of their ends.
#[test]
fn many_lines_over_each_other() {
    let line = |a: [f64; 2], b: [f64; 2]| LineString::new([a, b].map(Point::new).to_vec()).unwrap();
    let nested = |shift: f64| {
        let ends = (1..60).map(|i| f64::from(i) * 2.0 + shift);
        let along = ends.clone().map(|x| line([-x, 0.0], [x, 0.0]));
        let across = ends.map(|x| line([x, -x], [x, 1.0]));
        MultiLineString(along.chain(across).collect())
    };
    let (a, b) = (nested(0.0), nested(1.0));
    let relation = a.relate(&b).unwrap();
    assert_eq!(relation.to_string(), "1010F0102");
    assert_eq!(b.relate(&a).unwrap(), relation.transposed());
}

#[test]
fn point_on_a_side_of_its_collection() {
    let square = Polygon::from(Aabb::from_corners(
        Point::new([0.0, 0.0]),
        Point::new([2.0, 2.0]),
    ));
    let p = Point::new([1.0, 0.0]);
    let both = geom_core::GeometryCollection(vec![square.into(), p.into()]);
    assert_eq!(both.relate(&p).unwrap().to_string(), "FF20F1FF2");
    assert_eq!(both.locate(&p), Some(Location::Inside));
}
