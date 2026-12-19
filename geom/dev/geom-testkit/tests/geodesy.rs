// SPDX-License-Identifier: MIT OR Apache-2.0
//! Geodesics: compared with the test set of `GeographicLib`, computed with 100 digits.
#![allow(clippy::float_cmp, clippy::unwrap_used)] // Test code.

use geom_core::{Aabb, Area, LineString, LinearRing, Point, Point2, Polygon};
use geom_geo::{Ellipsoid, Error, Geodesic, haversine, vincenty};
use geom_testkit::read_data;
use proptest::collection::vec;
use proptest::prelude::*;

fn earth() -> Geodesic {
    Geodesic::new(&Ellipsoid::WGS84)
}

/// Difference between two angles in degrees, without full turns.
fn turn(a: f64, b: f64) -> f64 {
    let d = (a - b) % 360.0;
    d - (d / 360.0).round() * 360.0
}

/// Distance in meters between two points very close to each other.
fn gap(a: Point2<f64>, b: Point2<f64>) -> f64 {
    let degree = 6_378_137.0_f64.to_radians();
    let east = turn(a.x(), b.x()) * a.y().to_radians().cos();
    east.hypot(a.y() - b.y()) * degree
}

#[derive(Debug, Default)]
struct Worst {
    distance: f64,
    start_azimuth: f64,
    end_azimuth: f64,
    end: f64,
    area: f64,
    vincenty: f64,
    haversine: f64,
    diverged: usize,
}

/// The 15 nm of milestone J7, on every case of a file.
fn check(text: &str) -> Worst {
    let earth = earth();
    let mut worst = Worst::default();
    for line in text.lines() {
        let columns: Vec<f64> = line
            .split_whitespace()
            .map(|x| x.parse().unwrap())
            .collect();
        let [lat1, lon1, azi1, lat2, lon2, azi2, s12, _, m12, area] = columns[..] else {
            unreachable!("10 columns");
        };
        let (from, to) = (Point::new([lon1, lat1]), Point::new([lon2, lat2]));

        let path = earth.inverse(from, to).unwrap();
        let grow = |worst: &mut f64, error: f64| *worst = worst.max(error.abs());
        grow(&mut worst.distance, path.distance - s12);
        // An error on an azimuth moves the other end by this angle times the reduced length.
        // This has no meaning if all paths from one end meet close to the other one.
        let [start, end] = [(path.start_azimuth, azi1), (path.end_azimuth, azi2)]
            .map(|(a, b)| turn(a, b).to_radians() * m12);
        if m12.abs() > 1.0 {
            grow(&mut worst.start_azimuth, start);
            grow(&mut worst.end_azimuth, end);
        }

        let (end, azimuth) = earth.direct(from, azi1, s12).unwrap();
        grow(&mut worst.end, gap(end, to));
        assert!(
            turn(azimuth, azi2).abs() < 1e-5 || lat2.abs() > 89.0,
            "{line}"
        );

        // The area below the path, if it does not cross the equator.
        let width = turn(lon2, lon1).abs();
        if lat1 * lat2 > 0.0 && width < 179.0 && width > 1e-6 {
            let corners = [from, to, Point::new([lon2, 0.0]), Point::new([lon1, 0.0])];
            let ring = LinearRing::from_open(corners.to_vec()).unwrap();
            let actual = earth.area(&Polygon::new(ring, vec![])).unwrap();
            grow(&mut worst.area, actual - area.abs());
        }

        match vincenty(from, to, &Ellipsoid::WGS84) {
            Ok(distance) => grow(&mut worst.vincenty, distance - s12),
            Err(e) => {
                assert_eq!(e, Error::NoConvergence);
                assert!(s12 > 19.9e6, "{line}");
                worst.diverged += 1;
            }
        }
        let sphere = haversine(from, to, Ellipsoid::WGS84.mean_radius());
        if s12 > 1.0 {
            grow(&mut worst.haversine, sphere / s12 - 1.0);
        }
    }
    println!("{} lines, {worst:?}", text.lines().count());
    worst
}

fn check_file(path: &str) {
    let Some(content) = read_data(path) else {
        eprintln!("skipped: run scripts/fetch-data for {path}");
        return;
    };
    let worst = check(&String::from_utf8(content).unwrap());
    assert!(worst.distance < 15e-9);
    assert!(worst.start_azimuth < 15e-9);
    assert!(worst.end_azimuth < 15e-9);
    assert!(worst.end < 15e-9);
    // In square meters, for up to a quarter of the Earth.
    assert!(worst.area < 1.0);
    assert!(worst.vincenty < 5e-4);
    assert!(worst.haversine < 6e-3);
}

#[test]
fn cases_of_geographiclib() {
    check_file("geodesy-short/GeodTest-short.dat.gz");
}

#[test]
#[ignore = "500 000 cases, to download: scripts/fetch-data geodesy"]
fn all_cases_of_geographiclib() {
    check_file("geodesy/GeodTest.dat");
}

fn ring(points: &[[f64; 2]]) -> Polygon<f64> {
    let points = points.iter().map(|p| Point::new(*p)).collect();
    Polygon::new(LinearRing::from_open(points).unwrap(), vec![])
}

/// Polygons of the tests of `GeographicLib`.
#[test]
fn areas_around_poles_and_meridians() {
    let check = |points: &[[f64; 2]], area: f64, perimeter: f64| {
        let polygon = ring(points);
        let actual = earth().area(&polygon).unwrap();
        assert!((actual - area).abs() < 1.0, "{actual} {area}");
        let outline = LineString::new(polygon.rings()[0].points().to_vec()).unwrap();
        let actual = earth().length(&outline).unwrap();
        assert!((actual - perimeter).abs() < 1e-4, "{actual} {perimeter}");
        // The same area in the other direction, and from any corner.
        for i in 0..points.len() {
            let mut turned = points.to_vec();
            turned.rotate_left(i);
            assert!((earth().area(&ring(&turned)).unwrap() - area).abs() < 1.0);
            turned.reverse();
            assert!((earth().area(&ring(&turned)).unwrap() - area).abs() < 1.0);
        }
    };
    let pole = [[0.0, 89.0], [90.0, 89.0], [180.0, 89.0], [270.0, 89.0]];
    check(&pole, 24_952_305_678.0, 631_819.874_5);
    let pole = pole.map(|[lon, lat]| [lon, -lat]);
    check(&pole, 24_952_305_678.0, 631_819.874_5);
    let origin = [[-1.0, 0.0], [0.0, -1.0], [1.0, 0.0], [0.0, 1.0]];
    check(&origin, 24_619_419_146.0, 627_598.273_1);
    // Across the meridian 180°.
    let far = [[179.0, 0.0], [180.0, -1.0], [-179.0, 0.0], [180.0, 1.0]];
    check(&far, 24_619_419_146.0, 627_598.273_1);
    let eighth = [[0.0, 90.0], [0.0, 0.0], [90.0, 0.0]];
    check(&eighth, 63_758_202_715_511.0, 30_022_685.630_0);
}

#[test]
fn special_paths() {
    let earth = earth();
    let path = |from: [f64; 2], to: [f64; 2]| {
        let path = earth.inverse(Point::new(from), Point::new(to)).unwrap();
        (path.distance, path.start_azimuth, path.end_azimuth)
    };
    assert_eq!(path([3.0, 20.0], [3.0, 20.0]).0, 0.0);
    // Along the equator, a meridian, and through a pole.
    let quarter = 6_378_137.0 * core::f64::consts::FRAC_PI_2;
    let (distance, start, end) = path([0.0, 0.0], [90.0, 0.0]);
    assert!((distance - quarter).abs() < 1e-8);
    assert_eq!((start, end), (90.0, 90.0));
    let (distance, start, _) = path([10.0, 0.0], [10.0, 90.0]);
    assert!((distance - 10_001_965.729_312).abs() < 1e-5);
    assert_eq!(start, 0.0);
    assert!(
        (path([0.0, 80.0], [180.0, 80.0]).0 - 2.0 * path([0.0, 80.0], [0.0, 90.0]).0).abs() < 1e-7
    );
    // Opposite points of the equator: through a pole, which is shorter.
    let (distance, ..) = path([0.0, 0.0], [180.0, 0.0]);
    assert!((distance - 2.0 * 10_001_965.729_312).abs() < 1e-5);
    // Longitudes may make several turns.
    let [a, b] = [
        path([370.0, 5.0], [-350.0, 6.0]).0,
        path([10.0, 5.0], [10.0, 6.0]).0,
    ];
    assert!((a - b).abs() < 1e-9);

    for bad in [[0.0, 90.1], [0.0, f64::NAN], [f64::INFINITY, 0.0]] {
        let (bad, good) = (Point::new(bad), Point::new([0.0, 0.0]));
        assert_eq!(earth.inverse(bad, good), Err(Error::InvalidCoordinate));
        assert_eq!(earth.inverse(good, bad), Err(Error::InvalidCoordinate));
        assert!(earth.direct(bad, 0.0, 1.0).is_err());
        assert!(vincenty(good, bad, &Ellipsoid::WGS84).is_err());
    }
    let origin = Point::new([0.0, 0.0]);
    assert!(earth.direct(origin, f64::NAN, 1.0).is_err());
    assert!(earth.direct(origin, 0.0, f64::INFINITY).is_err());
    assert_eq!(
        Ellipsoid::new(6_378_137.0, 0.02),
        Err(Error::InvalidEllipsoid)
    );
    assert_eq!(Ellipsoid::new(0.0, 0.0), Err(Error::InvalidEllipsoid));
}

/// Cases that were once wrong in `GeographicLib`, from its own tests: each guards against a
/// rounding error.
#[test]
#[allow(clippy::excessive_precision)]
fn difficult_paths() {
    // Both points, latitude first, then the distance, both azimuths, and their precision.
    let cases = [
        (
            [40.6, -73.8, 49.016_666_67, 2.55],
            5_853_226.0,
            [53.470_22, 111.593_67],
            [0.5, 5e-6],
        ),
        (
            [36.493_349_428_792, 0.0, 36.493_349_428_792_01, 8e-7],
            0.072,
            [f64::NAN; 2],
            [5e-4, 0.0],
        ),
        (
            [
                88.202_499_451_857,
                0.0,
                -88.202_499_451_857,
                179.981_022_032_992_859_592,
            ],
            20_003_898.214,
            [f64::NAN; 2],
            [5e-4, 0.0],
        ),
        (
            [
                89.262_080_389_218,
                0.0,
                -89.262_080_389_218,
                179.992_207_982_775_375_662,
            ],
            20_003_925.854,
            [f64::NAN; 2],
            [5e-4, 0.0],
        ),
        (
            [
                89.333_123_580_033,
                0.0,
                -89.333_123_580_032_997_687,
                179.992_958_123_601_484_22,
            ],
            20_003_926.881,
            [f64::NAN; 2],
            [5e-4, 0.0],
        ),
        (
            [
                56.320_923_501_171,
                0.0,
                -56.320_923_501_171,
                179.664_747_671_772_880_215,
            ],
            19_993_558.287,
            [f64::NAN; 2],
            [5e-4, 0.0],
        ),
        (
            [
                52.784_459_512_564,
                0.0,
                -52.784_459_512_563_990_912,
                179.634_407_464_943_777_557,
            ],
            19_991_596.095,
            [f64::NAN; 2],
            [5e-4, 0.0],
        ),
        (
            [
                48.522_876_735_459,
                0.0,
                -48.522_876_735_458_982_93,
                179.599_720_456_223_079_643,
            ],
            19_989_144.774,
            [f64::NAN; 2],
            [5e-4, 0.0],
        ),
        (
            [0.0, 0.0, 0.0, 179.0],
            19_926_189.0,
            [90.0, 90.0],
            [0.5, 5e-6],
        ),
        (
            [0.0, 0.0, 0.0, 179.5],
            19_980_862.0,
            [55.966_50, 124.033_50],
            [0.5, 5e-6],
        ),
        (
            [0.0, 0.0, 0.0, 180.0],
            20_003_931.0,
            [0.0, 180.0],
            [0.5, 5e-6],
        ),
        (
            [0.0, 0.0, 1.0, 180.0],
            19_893_357.0,
            [0.0, 180.0],
            [0.5, 5e-6],
        ),
        (
            [5.0, 1e-14, 10.0, 180.0],
            18_345_191.174_332_713,
            [3.5e-14, 179.999_999_999_999_96],
            [5e-9, 3e-14],
        ),
        (
            [
                -(41.0 + 19.0 / 60.0),
                174.0 + 49.0 / 60.0,
                40.0 + 58.0 / 60.0,
                -5.5,
            ],
            19_960_543.857_179,
            [160.391_376_496_64, 19.500_429_251_76],
            [5e-7, 5e-12],
        ),
        (
            [27.2, 0.0, -27.1, 179.5],
            19_974_354.765_767,
            [45.824_687_167_58, 134.227_765_326_70],
            [5e-7, 5e-12],
        ),
        (
            [20.001, 0.0, 20.001, 0.0],
            0.0,
            [180.0, 180.0],
            [1e-8, 1e-13],
        ),
        ([90.0, 0.0, 90.0, 180.0], 0.0, [0.0, 180.0], [1e-8, 1e-13]),
        (
            [37.757_540_000_000_006, -122.470_18, 37.757_54, -122.470_177],
            0.264,
            [89.999_999_23, 90.000_001_06],
            [5e-4, 1e-7],
        ),
        (
            [45.0, 0.0, -45.0, 179.572_719],
            19_987_083.007,
            [90.000_000_28; 2],
            [5e-4, 1e-8],
        ),
        (
            [54.1589, 15.3872, 54.1591, 15.3877],
            39.527_686_385,
            [55.723_110_355, 55.723_515_675],
            [5e-9, 5e-9],
        ),
    ];
    for ([lat1, lon1, lat2, lon2], distance, azimuths, [precision, angle]) in cases {
        let path = earth()
            .inverse(Point::new([lon1, lat1]), Point::new([lon2, lat2]))
            .unwrap();
        assert!(
            (path.distance - distance).abs() <= precision,
            "{path:?} {distance}"
        );
        for (actual, expected) in [path.start_azimuth, path.end_azimuth]
            .into_iter()
            .zip(azimuths)
        {
            // Also in the direction: −180° is not 180° here, unless the point is the same.
            assert!(
                expected.is_nan() || (actual - expected).abs() <= angle,
                "{path:?}"
            );
        }
    }
    // Directions on each side of a meridian, however close.
    let go = |[lat, lon]: [f64; 2], azimuth, distance| {
        let (p, azimuth) = earth()
            .direct(Point::new([lon, lat]), azimuth, distance)
            .unwrap();
        [p.y(), p.x(), azimuth]
    };
    let close = |actual: [f64; 3], expected: [f64; 3]| {
        let is_close = actual
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 5e-6);
        assert!(is_close, "{actual:?} {expected:?}");
    };
    close(
        go([40.639_722_22, -73.778_888_89], 53.5, 5.85e6),
        [49.014_67, 2.561_06, 111.629_47],
    );
    close(go([45.0, 0.0], -3e-18, 1e7), [45.306_32, -180.0, -180.0]);
    close(go([45.0, 0.0], 3e-18, 1e7), [45.306_32, 180.0, 180.0]);
    close(go([90.0, 10.0], 180.0, -1e6), [81.046_23, -170.0, 0.0]);
    let [lat, ..] = go([0.017_777_455_899_97, 30.0], 0.0, 10e6);
    assert!((lat - 90.0).abs() < 5e-6);
}

#[test]
fn difficult_areas() {
    let check = |points: &[[f64; 2]], expected: f64| {
        let points: Vec<_> = points.iter().map(|[lat, lon]| [*lon, *lat]).collect();
        let area = earth().area(&ring(&points)).unwrap();
        assert!((area - expected).abs() < 1.0, "{area} {expected}");
    };
    check(
        &[[89.0, 0.1], [89.0, 90.1], [89.0, -179.9]],
        12_476_152_838.5,
    );
    for tiny in [-1e-14, 1e-14] {
        check(&[[9.0, tiny], [9.0, 180.0], [9.0, 0.0]], 0.0);
        check(&[[9.0, tiny], [9.0, 0.0], [9.0, 180.0]], 0.0);
    }
    check(&[[2.0, 1.0], [1.0, 2.0], [3.0, 3.0]], 18_454_562_325.451_19);
    let ring = [60.0, 180.0, -60.0].map(|lon| [45.0, lon]);
    check(&ring, 39_433_884_866_571.43);
    // Corners on the meridian 0°, the second one exactly.
    check(&[[10.0, -10.0], [0.0, 0.0], [0.0, 10.0], [20.0, 0.0]], {
        let parts = [
            [[10.0, -10.0], [0.0, 0.0], [20.0, 0.0]],
            [[0.0, 0.0], [0.0, 10.0], [20.0, 0.0]],
        ];
        let shifted = parts.map(|part| part.map(|[lat, lon]| [lon + 50.0, lat]));
        shifted
            .iter()
            .map(|part| earth().area(&self::ring(part)).unwrap())
            .sum()
    });
}

/// Places on a coarse grid too: same latitudes, opposite points, poles.
fn place() -> impl Strategy<Value = Point2<f64>> {
    prop_oneof![
        (-180.0..180.0_f64, -90.0..=90.0_f64).prop_map(|(x, y)| Point::new([x, y])),
        (-4..=4_i32, -2..=2_i32).prop_map(|(x, y)| Point::new([x, y].map(|i| f64::from(i) * 45.0))),
        ((-1e-3..1e-3_f64), (-1e-3..1e-3_f64)).prop_map(|(x, y)| Point::new([x, y])),
    ]
}

proptest! {
    #[test]
    fn direct_and_inverse_agree(from in place(), to in place(), flattening in 0.0..0.01_f64) {
        let ellipsoid = Ellipsoid::new(6_378_137.0, flattening).unwrap();
        let geodesic = Geodesic::new(&ellipsoid);
        let path = geodesic.inverse(from, to).unwrap();
        let (end, azimuth) = geodesic.direct(from, path.start_azimuth, path.distance).unwrap();
        prop_assert!(gap(end, to) < 1e-7, "{:?} {:?} {}", path, end, gap(end, to));
        if to.y().abs() < 89.0 && path.distance > 1.0 && path.distance < 19e6 {
            prop_assert!(turn(azimuth, path.end_azimuth).abs() < 1e-6);
        }
        // Symmetric, and not longer than through any third point.
        let back = geodesic.distance(to, from).unwrap();
        prop_assert!((back - path.distance).abs() < 1e-8);
        let around = |p| geodesic.distance(from, p).unwrap() + geodesic.distance(p, to).unwrap();
        prop_assert!(path.distance < around(Point::new([20.0, 10.0])) + 1e-7);
    }

    /// On a sphere, formulas are exact.
    #[test]
    fn spheres(from in place(), to in place()) {
        let sphere = Ellipsoid::new(1e6, 0.0).unwrap();
        let distance = Geodesic::new(&sphere).distance(from, to).unwrap();
        // The sine is flat at the opposite point.
        let tolerance = if distance > 3.1e6 { 0.1 } else { 1e-6 };
        prop_assert!((haversine(from, to, 1e6) - distance).abs() < tolerance);
    }

    /// Triangles that share a side add up.
    #[test]
    fn areas_add_up(points in vec((-60.0..60.0_f64, -60.0..60.0_f64), 3)) {
        let corners: Vec<_> = points.iter().map(|(x, y)| [*x, *y]).collect();
        let earth = earth();
        let [a, b, c] = corners[..] else { unreachable!() };
        let path = earth.inverse(Point::new(a), Point::new(b)).unwrap();
        let (middle, _) =
            earth.direct(Point::new(a), path.start_azimuth, path.distance * 0.3).unwrap();
        let middle = middle.to_array();
        let area = |points: [[f64; 2]; 3]| earth.area(&ring(&points)).unwrap();
        let parts = area([a, middle, c]) + area([middle, b, c]);
        prop_assert!((area([a, b, c]) - parts).abs() < 1.0);
    }
}

#[test]
fn small_areas_are_like_in_the_plane() {
    let square = Polygon::from(Aabb::from_corners(
        Point::new([0.0, 0.0]),
        Point::new([1e-3, 1e-3]),
    ));
    let [east, north] = [[1e-3, 0.0], [0.0, 1e-3]].map(Point::new);
    let side = |p| earth().distance(Point::new([0.0, 0.0]), p).unwrap();
    let area = earth().area(&square).unwrap();
    assert!((area / (side(east) * side(north)) - 1.0).abs() < 1e-6);
    let hole = LinearRing::from_open(
        [[2e-4, 2e-4], [2e-4, 8e-4], [8e-4, 2e-4]]
            .map(Point::new)
            .to_vec(),
    );
    let with_hole = Polygon::new(square.rings()[0].clone(), vec![hole.unwrap()]);
    let expected = 1.0 - with_hole.area() / square.area();
    assert!((1.0 - earth().area(&with_hole).unwrap() / area - expected).abs() < 1e-6);
}
