// SPDX-License-Identifier: MIT OR Apache-2.0
//! Boolean operations: properties, exact results on cells, and the JTS test suite.
#![allow(clippy::float_cmp, clippy::unwrap_used)] // Test code.

use geom_algo::{BooleanOp, BooleanOps, PrecisionModel, Validate, union_all};
use geom_core::{
    Aabb, Area, BoundingBox, ClosestPoint, Contains, Geometry, Location, MultiPolygon, Perimeter,
    Point, Point2, Polygon, Vector,
};
use geom_testkit::{integer_star, jts, point, polygon};
use proptest::collection::vec;
use proptest::prelude::*;

const OPERATIONS: [BooleanOp; 4] = [
    BooleanOp::Union,
    BooleanOp::Intersection,
    BooleanOp::Difference,
    BooleanOp::SymmetricDifference,
];

fn expected(operation: BooleanOp, a: bool, b: bool) -> bool {
    match operation {
        BooleanOp::Union => a || b,
        BooleanOp::Intersection => a && b,
        BooleanOp::Difference => a && !b,
        BooleanOp::SymmetricDifference => a != b,
    }
}

fn moved(polygon: &Polygon<f64>, f: impl Fn(Point2<f64>) -> Point2<f64>) -> Polygon<f64> {
    let ring = |ring: &geom_core::LinearRing<f64>| {
        geom_core::LinearRing::new(ring.points().iter().map(|p| f(*p)).collect()).unwrap()
    };
    let mut rings = polygon.rings().iter().map(ring);
    let exterior = rings.next().unwrap();
    Polygon::new(exterior, rings.collect())
}

/// Two polygons around the origin, so that most of them meet.
fn pair() -> impl Strategy<Value = (Polygon<f64>, Polygon<f64>)> {
    let centered = || {
        (polygon(), point(8.0)).prop_map(|(polygon, shift)| {
            let center = polygon.bounding_box().unwrap().center();
            moved(&polygon, |p| p - center.to_vector() + shift.to_vector())
        })
    };
    let integer = || {
        let to_float = |p: &geom_core::LinearRing<i64>| {
            #[allow(clippy::cast_precision_loss)]
            let points = p.points().iter().map(|p| p.map(|x| x as f64)).collect();
            geom_core::LinearRing::new(points).unwrap()
        };
        integer_star(5).prop_map(move |p| Polygon::new(to_float(&p.rings()[0]), vec![]))
    };
    // Nearly the same polygon twice: sides very close to each other.
    let close = (centered(), point(1e-13)).prop_map(|(a, shift)| {
        let b = moved(&a, |p| p + shift.to_vector());
        (a, b)
    });
    prop_oneof![
        4 => (centered(), centered()),
        3 => (integer(), integer()),
        1 => close,
        1 => centered().prop_map(|a| (a.clone(), a)),
    ]
}

/// Checks the result at random points, far enough from the outlines.
fn check_points(
    [a, b]: [&MultiPolygon<f64>; 2],
    result: &MultiPolygon<f64>,
    operation: BooleanOp,
    points: &[Point2<f64>],
    tolerance: f64,
) -> Result<(), TestCaseError> {
    for p in points {
        let is_close = |g: &MultiPolygon<f64>| {
            let rings = g.0.iter().flat_map(Polygon::rings);
            rings
                .flat_map(|r| r.segments())
                .any(|s| s.distance(*p).unwrap() <= tolerance)
        };
        if is_close(a) || is_close(b) {
            continue;
        }
        let is_in = |g: &MultiPolygon<f64>| g.locate(p).unwrap() == Location::Inside;
        prop_assert_eq!(is_in(result), expected(operation, is_in(a), is_in(b)));
    }
    Ok(())
}

/// Cells of a board of 6 × 6 squares.
type Cells = [[bool; 6]; 6];

fn squares(cells: &Cells) -> MultiPolygon<f64> {
    let cell = |i: u8, j: u8| {
        let corner = Point::new([f64::from(i), f64::from(j)]);
        Polygon::from(Aabb::from_corners(corner, corner + Vector::new([1.0, 1.0])))
    };
    let all = (0..6_u8).flat_map(|i| (0..6_u8).map(move |j| (i, j)));
    let chosen = all.filter(|(i, j)| cells[usize::from(*i)][usize::from(*j)]);
    MultiPolygon(chosen.map(|(i, j)| cell(i, j)).collect())
}

/// Number of cells, and of groups of cells that share sides.
fn count(cells: &Cells) -> (f64, usize) {
    let (mut left, mut area, mut groups) = (*cells, 0.0, 0);
    for start in 0..36 {
        let mut stack = vec![(start / 6, start % 6)];
        let mut is_new = true;
        while let Some((i, j)) = stack.pop() {
            if i < 6 && j < 6 && core::mem::replace(&mut left[i][j], false) {
                area += 1.0;
                groups += usize::from(core::mem::replace(&mut is_new, false));
                let (up, down) = (i.wrapping_sub(1), j.wrapping_sub(1));
                stack.extend([(i + 1, j), (up, j), (i, j + 1), (i, down)]);
            }
        }
    }
    (area, groups)
}

proptest! {
    #[test]
    fn results_are_valid_and_complete((a, b) in pair(), points in vec(point(20.0), 20)) {
        let areas = OPERATIONS.map(|operation| {
            let result = a.boolean(&b, operation, PrecisionModel::Floating).unwrap();
            (operation, result)
        });
        let [a, b] = [a, b].map(|p| MultiPolygon(vec![p]));
        for (operation, result) in &areas {
            prop_assert_eq!(result.validate(), vec![], "{:?}", operation);
            check_points([&a, &b], result, *operation, &points, 1e-9)?;
        }
        let [union, intersection, difference, symmetric] = areas.map(|(_, result)| result.area());
        let size = a.area() + b.area();
        prop_assert!((union + intersection - size).abs() <= 1e-11 * size);
        prop_assert!((difference + intersection - a.area()).abs() <= 1e-11 * size);
        prop_assert!((union - intersection - symmetric).abs() <= 1e-11 * size);
    }

    #[test]
    fn results_on_a_grid((a, b) in pair(), points in vec(point(20.0), 20)) {
        let [a, b] = [a, b].map(|p| MultiPolygon(vec![p]));
        for operation in OPERATIONS {
            let precision = PrecisionModel::Fixed { scale: 100.0 };
            let result = a.boolean(&b, operation, precision).unwrap();
            prop_assert_eq!(result.validate(), vec![], "{:?}", operation);
            check_points([&a, &b], &result, operation, &points, 0.04)?;
            for p in result.0.iter().flat_map(Polygon::rings).flat_map(|r| r.points()) {
                prop_assert!(p.to_array().iter().all(|x| ((x * 100.0).round() / 100.0 - x).abs() < 1e-12));
            }
        }
    }

    #[test]
    fn results_on_cells_are_exact(a in any::<Cells>(), b in any::<Cells>(), holes in 0..3_u8) {
        // Mostly full boards have holes.
        let fill = |cells: Cells, other: &Cells| -> Cells {
            core::array::from_fn(|i| core::array::from_fn(|j| cells[i][j] || (holes > 0 && other[j][i])))
        };
        let (a, b) = (fill(a, &b), b);
        for operation in OPERATIONS {
            let result = squares(&a).boolean(&squares(&b), operation, PrecisionModel::Floating).unwrap();
            let cells: Cells = core::array::from_fn(|i| {
                core::array::from_fn(|j| expected(operation, a[i][j], b[i][j]))
            });
            prop_assert_eq!(result.validate(), vec![]);
            prop_assert_eq!((result.area(), result.0.len()), count(&cells));
        }
        let union = union_all(&squares(&a).0, PrecisionModel::Floating).unwrap();
        prop_assert_eq!((union.area(), union.0.len()), count(&a));
    }
}

// --- JTS ----------------------------------------------------------------------------------

/// Polygons of a geometry, without its points and lines.
fn surfaces(geometry: &Geometry<f64>) -> MultiPolygon<f64> {
    match geometry {
        Geometry::Polygon(g) if g.exterior().is_some() => MultiPolygon(vec![g.clone()]),
        Geometry::MultiPolygon(g) => g.clone(),
        Geometry::GeometryCollection(g) => {
            MultiPolygon(g.0.iter().flat_map(|g| surfaces(g).0).collect())
        }
        _ => MultiPolygon(vec![]),
    }
}

fn is_surface(geometry: &Geometry<f64>) -> bool {
    matches!(geometry, Geometry::Polygon(_) | Geometry::MultiPolygon(_))
}

const FILES: &[&str] = &[
    "general/TestNGOverlayA.xml",
    "general/TestNGOverlayAPrec.xml",
    "general/TestNGOverlayEmpty.xml",
    "general/TestOverlayAA.xml",
    "general/TestOverlayAAPrec.xml",
    "general/TestOverlayEmpty.xml",
    "general/TestUnaryUnion.xml",
    "general/TestUnaryUnionFloating.xml",
    "misc/TestOverlay.xml",
    "misc/geos-bug838-union.xml",
];

/// Areas computed with fractions by another program, for a part of the description of a case.
const EXACT_AREAS: &[(&str, f64)] = &[
    ("ticket/488", 7.675_787_582_455_98e-5),
    ("ticket/737", 10_112.971_262_007_684),
    ("ticket/838", 56_690.528_534_465_16),
    ("OLD robustness", 2.949_969_327_002_459e-6),
];

#[test]
fn results_of_jts() {
    let names = [
        ("union", BooleanOp::Union),
        ("intersection", BooleanOp::Intersection),
        ("difference", BooleanOp::Difference),
        ("symdifference", BooleanOp::SymmetricDifference),
    ];
    let robust = jts::files("robust/overlay").unwrap_or_default();
    let files: Vec<&str> = FILES
        .iter()
        .copied()
        .chain(robust.iter().map(String::as_str))
        .collect();
    let (mut count, mut confirmed, mut failures) = (0, 0, Vec::new());
    for (name, operation) in names {
        for suffix in ["", "NG", "SR"] {
            let Some(cases) = jts::cases(&files, &format!("{name}{suffix}")) else {
                eprintln!("skipped: run scripts/fetch-data jts");
                return;
            };
            for case in cases {
                let a = jts::read(&case.a);
                let b = case
                    .b
                    .as_deref()
                    .map_or(Some(MultiPolygon(vec![]).into()), jts::read);
                let (Some(a), Some(b), Some(result)) = (a, b, jts::read(&case.expected)) else {
                    continue;
                };
                // Points and lines are not supported yet.
                if !is_surface(&a) || !is_surface(&b) {
                    continue;
                }
                let scale = case
                    .parameter
                    .as_deref()
                    .and_then(|s| s.parse().ok())
                    .or(case.scale);
                let precision = scale.map_or(PrecisionModel::Floating, |scale| {
                    PrecisionModel::Fixed { scale }
                });
                let (a, b, expected) = (surfaces(&a), surfaces(&b), surfaces(&result));
                let actual = a.boolean(&b, operation, precision).unwrap();
                let difference = actual.symmetric_difference(&expected).unwrap().area();
                count += 1;
                let size = a.area().max(b.area());
                let rings = |g: &MultiPolygon<f64>| {
                    (
                        g.0.len(),
                        g.0.iter().map(|p| p.rings().len()).sum::<usize>(),
                    )
                };
                if difference > 1e-9 * size
                    || !actual.is_valid()
                    || rings(&actual) != rings(&expected)
                {
                    // The parts are not the same, but very thin: ours must be as close to the exact
                    // area as rounded coordinates allow.
                    let exact = EXACT_AREAS.iter().find(|(text, exact)| {
                        case.name.contains(text) && (expected.area() - exact).abs() < 0.01 * exact
                    });
                    if let Some((_, exact)) = exact {
                        let [ours, theirs] = [&actual, &expected].map(|g| (g.area() - exact).abs());
                        println!("{}: error {ours:e}, JTS {theirs:e}", case.name);
                        let around = a.bounding_box().unwrap().union(&b.bounding_box().unwrap());
                        let corners = [around.min(), around.max()];
                        let largest = corners
                            .map(|p| p.to_vector().max_norm())
                            .into_iter()
                            .fold(0.0, f64::max);
                        let limit = f64::EPSILON * largest * (a.perimeter() + b.perimeter());
                        assert!(actual.is_valid() && ours < limit);
                        confirmed += 1;
                        continue;
                    }
                    failures.push(format!(
                        "{} {name}{suffix}: area {difference:e} of {size:e}, {:?} for {:?}, {:?}",
                        case.name,
                        rings(&actual),
                        rings(&expected),
                        actual.validate(),
                    ));
                }
            }
        }
    }
    println!("{count} cases, {} failures", failures.len());
    failures.iter().for_each(|f| println!("{f}"));
    assert!(count > 300);
    assert_eq!((confirmed, failures.len()), (4, 0));
}

/// Real cases where other libraries have failed: compares areas between operations.
#[test]
fn robustness_cases_of_jts() {
    let files = jts::files("robust/overlay");
    let files: Option<Vec<&str>> = files
        .as_ref()
        .map(|f| f.iter().map(String::as_str).collect());
    let Some(cases) = files.and_then(|files| jts::cases(&files, "overlayAreaTest")) else {
        eprintln!("skipped: run scripts/fetch-data jts");
        return;
    };
    let (mut count, mut failures) = (0, Vec::new());
    for case in &cases {
        let b = case.b.as_deref().and_then(jts::read);
        let (Some(a), Some(b)) = (jts::read(&case.a), b) else {
            continue;
        };
        if !is_surface(&a) || !is_surface(&b) {
            continue;
        }
        let (a, b) = (surfaces(&a), surfaces(&b));
        let results =
            OPERATIONS.map(|operation| a.boolean(&b, operation, PrecisionModel::Floating).unwrap());
        let are_valid = results.iter().all(Validate::is_valid);
        let [union, intersection, difference, symmetric] = results.map(|g| g.area());
        let size = a.area() + b.area();
        let error = (union + intersection - size)
            .abs()
            .max((difference + intersection - a.area()).abs())
            .max((union - intersection - symmetric).abs());
        count += 1;
        if !are_valid || error > 1e-9 * size {
            let inputs = (a.is_valid(), b.is_valid());
            failures.push(format!(
                "{}: valid {are_valid}, error {error:e} of {size:e}, inputs {inputs:?}",
                case.name
            ));
        }
    }
    println!("{count} cases, {} failures", failures.len());
    failures.iter().for_each(|f| println!("{f}"));
    assert!(count > 1500);
    assert!(failures.is_empty());
}
