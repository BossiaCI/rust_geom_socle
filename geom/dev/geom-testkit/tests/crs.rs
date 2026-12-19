// SPDX-License-Identifier: MIT OR Apache-2.0
//! Projections, datums and coordinate systems: compared with PROJ, and with exact values.
#![allow(clippy::float_cmp, clippy::unwrap_used)] // Test code.

use geom_core::{
    Aabb, Geometry, GeometryCollection, LineString, MultiLineString, MultiPoint, MultiPolygon,
    Point, Point2, Point3, Polygon,
};
use geom_geo::{
    Crs, Datum, Ellipsoid, Error, Geodesic, Helmert, Origin, Projection, molodensky, utm_zone,
};
use geom_testkit::read_data;
use proptest::prelude::*;

/// Distance in meters between two points very close to each other.
fn gap(a: Point2<f64>, b: Point2<f64>) -> f64 {
    let degree = 6_378_137.0_f64.to_radians();
    let turn = (a.x() - b.x() + 540.0).rem_euclid(360.0) - 180.0;
    (turn * a.y().to_radians().cos()).hypot(a.y() - b.y()) * degree
}

/// Without the height.
fn flat(p: Point3<f64>) -> Point2<f64> {
    Point::new([p.x(), p.y()])
}

/// Criterion of milestone J7: 1 mm from PROJ over Africa, and 1 mm after a round trip.
///
/// The largest gaps, 0.1 mm, come from PROJ: it rounds the ellipsoid of Namibia, and does not
/// change the one of datums that are the same as WGS 84.
#[test]
fn same_results_as_proj() {
    let text = include_str!("data/proj.txt");
    let (mut projected, mut shifted) = (0, 0);
    let (mut worst, mut worst_back, mut worst_shift) = (0.0_f64, 0.0_f64, 0.0_f64);
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let columns: Vec<&str> = line.split(' ').collect();
        let code: u32 = columns[1].parse().unwrap();
        let x: Vec<f64> = columns[2..].iter().map(|x| x.parse().unwrap()).collect();
        let (from, to) = (Point::new([x[0], x[1]]), Point::new([x[2], x[3]]));
        if columns[0] == "P" {
            let crs = Crs::from_epsg(code).unwrap();
            let actual = crs.from_geographic(from).unwrap();
            let error = (actual - to).norm() * crs.unit();
            assert!(error < 1e-3, "{line}: {actual:?}");
            let back = gap(crs.to_geographic(actual).unwrap(), from);
            assert!(back < 1e-6, "{line}: back with an error of {back} m");
            (worst, worst_back) = (worst.max(error), worst_back.max(back));
            projected += 1;
        } else {
            let mut all = Crs::epsg_codes().map(|code| Crs::from_epsg(code).unwrap());
            let (crs, shift) = all
                .find_map(|crs| Some((crs, crs.shifts().find(|s| s.code == code)?)))
                .unwrap();
            let crs = Crs::new(Datum::new(*crs.ellipsoid(), shift.helmert), None);
            let error = gap(crs.convert(from, &Crs::WGS84).unwrap(), to);
            assert!(error < 1e-3, "{line}: {error} m");
            worst_shift = worst_shift.max(error);
            let back = Crs::WGS84.convert(to, &crs).unwrap();
            // Heights are lost: they are the reason of this gap.
            assert!(gap(back, from) < 0.2, "{line}");
            shifted += 1;
        }
    }
    println!("{projected} projections: {worst} m, back {worst_back} m");
    println!("{shifted} transformations: {worst_shift} m");
    assert!(projected > 1000 && shifted > 400);
}

/// Values computed with many digits, far from the central meridian.
#[test]
#[ignore = "needs scripts/fetch-data geodesy: 34 MB"]
fn transverse_mercator_is_accurate() {
    let Some(text) = read_data("geodesy/TMcoords.dat") else {
        return eprintln!("skipped: run scripts/fetch-data geodesy");
    };
    let origin = Origin {
        scale: 0.9996,
        ..Origin::default()
    };
    let map = Projection::transverse_mercator(&Ellipsoid::WGS84, origin).unwrap();
    let mut worst = [[0.0_f64; 2]; 7];
    for line in core::str::from_utf8(&text).unwrap().lines() {
        let x: Vec<f64> = line.split(' ').map(|x| x.parse().unwrap()).collect();
        let from = Point::new([x[1], x[0]]);
        if from.x() > 60.0 {
            assert_eq!(map.project(from), Err(Error::OutsideDomain));
            continue;
        }
        let to = Point::new([x[2], x[3]]);
        // Distances are longer on the map, by the last column.
        let error = map.project(from).unwrap().distance(to) / x[5];
        let back = gap(map.unproject(to).unwrap(), from);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let part = &mut worst[(x[1] / 10.0) as usize];
        *part = [part[0].max(error), part[1].max(back)];
    }
    for (i, [there, back]) in worst.iter().enumerate() {
        println!(
            "{}° to {}°: {there:e} m, back {back:e} m",
            i * 10,
            i * 10 + 10
        );
    }
}

#[test]
fn equirectangular_keeps_distances() {
    let earth = Ellipsoid::CLARKE_1880_IGN;
    let origin = Origin {
        longitude: 10.0,
        latitude: -7.0,
        false_easting: 1000.0,
        false_northing: 2000.0,
        ..Origin::default()
    };
    let map = Projection::equirectangular(&earth, origin, 12.0).unwrap();
    let geodesic = Geodesic::new(&earth);
    for lat in [-90.0, -45.5, -7.0, 0.0, 12.0, 89.0] {
        let [start, end] = [-7.0, lat].map(|lat| Point::new([10.0, lat]));
        let p = map.project(end).unwrap();
        let distance = geodesic.distance(start, end).unwrap();
        assert!(((p.y() - 2000.0).abs() - distance).abs() < 1e-7, "{lat}");
        assert!((p.x() - 1000.0).abs() < 1e-9);
    }
    // Nearly a geodesic, if it is short enough.
    let [start, end] = [10.0, 10.001].map(|lon| Point::new([lon, 12.0]));
    let width = map.project(end).unwrap().x() - map.project(start).unwrap().x();
    assert!((width - geodesic.distance(start, end).unwrap()).abs() < 1e-6);
}

#[test]
fn molodensky_like_proj() {
    let (from, to) = (Ellipsoid::CLARKE_1880_ARC, Ellipsoid::WGS84);
    let shift = [-143.0, -90.0, -294.0]; // Arc 1950, transformation 1113.
    let start = Point::new([28.0, -15.0, 1200.0]);
    let p = molodensky(start, &from, &to, shift).unwrap();
    let expected = Point::new([27.999_885_350_702, -15.001_381_487_088, 1_202.053_834]);
    assert!(gap(flat(p), flat(expected)) < 1e-5, "{p:?}");
    assert!((p.z() - expected.z()).abs() < 1e-4, "{p:?}");
    let datum = Datum::new(from, Helmert::from_translation(shift));
    let precise = datum.convert(start, &Datum::WGS84).unwrap();
    assert!(gap(flat(p), flat(precise)) < 1.0);
    let pole = Point::new([0.0, 90.0, 0.0]);
    assert_eq!(
        molodensky(pole, &from, &to, shift),
        Err(Error::InvalidCoordinate)
    );
}

#[test]
fn positions_from_the_center() {
    let earth = Ellipsoid::WGS84;
    let cases = [
        ([0.0, 0.0, 0.0], [6_378_137.0, 0.0, 0.0]),
        ([90.0, 0.0, 10.0], [0.0, 6_378_147.0, 0.0]),
        ([0.0, 90.0, 0.0], [0.0, 0.0, 6_356_752.314_245_179]),
        ([0.0, -90.0, 5.0], [0.0, 0.0, -6_356_757.314_245_179]),
    ];
    for (geographic, expected) in cases.map(|(a, b)| (Point::new(a), Point::new(b))) {
        let p = earth.to_geocentric(geographic).unwrap();
        assert!((p - expected).norm() < 1e-8, "{p:?}");
        let back = earth.from_geocentric(p).unwrap();
        assert!((back - geographic).norm() < 1e-8, "{back:?}");
    }
    for p in [
        [0.0; 3],
        [1000.0, 0.0, 5.0],
        [f64::NAN, 0.0, 7e6],
        [f64::INFINITY; 3],
    ] {
        assert_eq!(
            earth.from_geocentric(Point::new(p)),
            Err(Error::OutsideDomain)
        );
    }
    for p in [
        [0.0, 90.1, 0.0],
        [f64::NAN, 0.0, 0.0],
        [0.0, 0.0, f64::INFINITY],
    ] {
        assert_eq!(
            earth.to_geocentric(Point::new(p)),
            Err(Error::InvalidCoordinate)
        );
    }
}

#[test]
fn limits_of_the_maps() {
    let earth = Ellipsoid::WGS84;
    let at = |longitude, latitude| Origin {
        longitude,
        latitude,
        ..Origin::default()
    };
    let outside = Err(Error::OutsideDomain);
    let pole = Point::new([50.0, 90.0]);

    let web = Projection::web_mercator();
    assert_eq!(web.project(pole), outside);
    assert_eq!(web.unproject(Point::new([2.1e7, 0.0])), outside);
    assert_eq!(web.unproject(Point::new([0.0, f64::INFINITY])), outside);
    assert_eq!(web.unproject(Point::new([f64::NAN, 0.0])), outside);
    for lon in [-180.0, 180.0] {
        let p = web.project(Point::new([lon, 85.0])).unwrap();
        assert_eq!(p.x().signum(), lon.signum());
        assert!(gap(web.unproject(p).unwrap(), Point::new([lon, 85.0])) < 1e-8);
    }

    // Both poles are points of these maps.
    let transverse = Projection::transverse_mercator(&earth, at(10.0, 0.0)).unwrap();
    for lat in [-90.0, 90.0] {
        let p = transverse.project(Point::new([50.0, lat])).unwrap();
        assert!(p.x().abs() < 1e-8);
        assert!((p.y().abs() - 10_001_965.729).abs() < 1e-3);
        assert_eq!(transverse.unproject(p).unwrap().y(), lat);
    }
    let beyond = transverse.project(Point::new([10.0, 90.0])).unwrap();
    assert_eq!(
        transverse.unproject(Point::new([0.0, beyond.y() + 1.0])),
        outside
    );
    assert_eq!(transverse.project(Point::new([95.0, 0.0])), outside);
    assert_eq!(transverse.project(Point::new([-170.0, 60.0])), outside);
    assert_eq!(transverse.unproject(Point::new([1e9, 0.0])), outside);

    for (lat, side) in [(30.0, 1.0), (-30.0, -1.0)] {
        let cone = Projection::lambert(&earth, at(0.0, lat)).unwrap();
        let center = cone.project(Point::new([50.0, 90.0 * side])).unwrap();
        assert_eq!(cone.unproject(center).unwrap().y(), 90.0 * side);
        assert_eq!(cone.project(Point::new([50.0, -90.0 * side])), outside);
        // Between the two edges of the map.
        assert_eq!(
            cone.unproject(center + geom_core::Vector::new([0.0, side])),
            outside
        );
        let p = Point::new([170.0, -40.0 * side]);
        assert!(gap(cone.unproject(cone.project(p).unwrap()).unwrap(), p) < 1e-6);
    }
    for map in [web, transverse] {
        for p in [[0.0, 91.0], [f64::INFINITY, 0.0], [0.0, f64::NAN]] {
            assert_eq!(map.project(Point::new(p)), Err(Error::InvalidCoordinate));
        }
    }
}

#[test]
fn wrong_parameters_are_refused() {
    let earth = Ellipsoid::WGS84;
    let invalid = Err(Error::InvalidProjection);
    let origin = Origin::default();
    let with_lat = |latitude| Origin { latitude, ..origin };
    assert_eq!(Projection::mercator(&earth, with_lat(1.0)), invalid);
    assert_eq!(Projection::lambert(&earth, origin), invalid);
    assert_eq!(Projection::lambert(&earth, with_lat(90.0)), invalid);
    assert_eq!(
        Projection::lambert_2sp(&earth, origin, [20.0, -20.0]),
        invalid
    );
    assert_eq!(
        Projection::lambert_2sp(&earth, origin, [20.0, f64::NAN]),
        invalid
    );
    assert_eq!(Projection::equirectangular(&earth, origin, 90.0), invalid);
    assert_eq!(Projection::utm(&earth, 0, true), invalid);
    assert_eq!(Projection::utm(&earth, 61, true), invalid);
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let origin = Origin {
            scale: bad,
            ..origin
        };
        assert_eq!(Projection::transverse_mercator(&earth, origin), invalid);
    }
    assert_eq!(
        Projection::transverse_mercator(&earth, with_lat(f64::NAN)),
        invalid
    );
}

#[test]
fn coordinate_systems() {
    for code in Crs::epsg_codes() {
        let crs = Crs::from_epsg(code).unwrap();
        assert_eq!(crs.code(), Some(code));
        assert!(!crs.name().is_empty());
        if crs.projection().is_some() {
            continue;
        }
        // The default transformation is one of the list.
        let is_listed = crs.shifts().any(|s| crs == crs.with_shift(s.helmert));
        let p = Point::new([15.0, 5.0]);
        let has_none = crs.convert(p, &Crs::WGS84) == Err(Error::UnknownShift);
        let is_wgs84 = crs.ellipsoid() == &Ellipsoid::WGS84 && crs.shifts().count() == 0;
        assert!(is_listed || has_none || is_wgs84, "{code}");
    }
    let mut codes: Vec<u32> = Crs::epsg_codes().collect();
    codes.sort_unstable();
    assert!(codes.windows(2).all(|c| c[0] < c[1]));
    for code in [0, 1113, 32_600, 32_661, 32_700, 32_761, 8441, u32::MAX] {
        assert_eq!(Crs::from_epsg(code), Err(Error::UnknownCrs));
    }

    // Lomé: its datum has no known transformation, but both systems share it.
    let [map, degrees] = [25_231, 4252].map(|code| Crs::from_epsg(code).unwrap());
    let p = Point::new([1.2, 6.2]);
    let q = degrees.convert(p, &map).unwrap();
    assert!(gap(map.convert(q, &degrees).unwrap(), p) < 1e-8);
    assert_eq!(map.convert(q, &Crs::WGS84), Err(Error::UnknownShift));
    let map = map.with_shift(Helmert::IDENTITY);
    assert!(map.convert(q, &Crs::WGS84).is_ok());
    assert_eq!(
        Crs::WGS84.convert(Point::new([0.0, 100.0]), &map),
        Err(Error::InvalidCoordinate)
    );
}

#[test]
fn geometries_are_converted() {
    let square = Polygon::from(Aabb::from_corners(
        Point::new([-4.1, 5.2]),
        Point::new([-4.0, 5.3]),
    ));
    let line = LineString::new(square.exterior().unwrap().points().to_vec()).unwrap();
    let parts = vec![
        Point::new([-4.0, 5.0]).into(),
        line.clone().into(),
        square.clone().into(),
        MultiPoint(line.points().to_vec()).into(),
        MultiLineString(vec![line.clone(), line]).into(),
        MultiPolygon(vec![square.clone(), square]).into(),
    ];
    let all = Geometry::from(GeometryCollection(parts));
    let map = Crs::from_epsg(2041).unwrap();
    let converted = Crs::WGS84.convert_geometry(&all, &map).unwrap();
    let points = |g: &Geometry<f64>| {
        let mut list = vec![];
        g.for_each_point(&mut |p| list.push(p));
        list
    };
    let expected = points(&all)
        .into_iter()
        .map(|p| Crs::WGS84.convert(p, &map).unwrap());
    assert_eq!(points(&converted), expected.collect::<Vec<_>>());
    let wrong = Geometry::from(Point::new([0.0, 95.0]));
    assert_eq!(
        Crs::WGS84.convert_geometry(&wrong, &map),
        Err(Error::InvalidCoordinate)
    );
}

#[test]
fn zones_of_utm() {
    let cases = [
        (-180.0, 1),
        (-174.1, 1),
        (-174.0, 2),
        (-4.0, 30),
        (0.0, 31),
        (39.0, 37),
        (179.9, 60),
        (180.0, 1),
        (-540.0, 1),
        (356.0, 30),
    ];
    for (lon, zone) in cases {
        assert_eq!(utm_zone(lon), Ok(zone), "{lon}");
    }
    assert_eq!(utm_zone(f64::NAN), Err(Error::InvalidCoordinate));
}

fn anywhere() -> impl Strategy<Value = Point3<f64>> {
    (-180.0..180.0, -90.0..=90.0, -1e4..1e6).prop_map(|(x, y, z)| Point::new([x, y, z]))
}

proptest! {
    #[test]
    fn geocentric_round_trip(p in anywhere(), flattening in 0.0..0.01) {
        let earth = Ellipsoid::new(6.4e6, flattening).unwrap();
        let back = earth.from_geocentric(earth.to_geocentric(p).unwrap()).unwrap();
        prop_assert!(gap(flat(back), flat(p)) < 1e-7, "{back:?}");
        prop_assert!((back.z() - p.z()).abs() < 1e-7);
    }

    #[test]
    fn datum_round_trip(
        p in anywhere(),
        translation in prop::array::uniform3(-1000.0..1000.0),
        rotation in prop::array::uniform3(-20.0..20.0),
        scale in -100.0..100.0,
    ) {
        let helmert = Helmert { translation, rotation, scale };
        let datum = Datum::new(Ellipsoid::CLARKE_1866, helmert);
        let back = Datum::WGS84.convert(datum.convert(p, &Datum::WGS84).unwrap(), &datum).unwrap();
        prop_assert!(gap(flat(back), flat(p)) < 1e-6 && (back.z() - p.z()).abs() < 1e-6);
    }

    #[test]
    fn projection_round_trip(
        lon0 in -180.0..180.0,
        lat0 in prop_oneof![-80.0..-2.0, 2.0..80.0],
        width in 0.0..10.0,
        (lon, lat) in (-59.0..59.0, -89.0..89.0),
        flattening in prop_oneof![Just(0.0), 0.002..0.004],
    ) {
        let earth = Ellipsoid::new(6_378_000.0, flattening).unwrap();
        let origin = Origin { longitude: lon0, latitude: lat0, scale: 0.999, false_easting: 5e5, false_northing: 1e6 };
        let on_equator = Origin { latitude: 0.0, ..origin };
        let maps = [
            Projection::mercator(&earth, on_equator),
            Projection::transverse_mercator(&earth, origin),
            Projection::transverse_mercator_south(&earth, origin),
            Projection::lambert(&earth, origin),
            Projection::lambert_2sp(&earth, origin, [lat0 - width / 10.0, lat0 + width / 10.0]),
            Projection::equirectangular(&earth, origin, lat0),
        ];
        let p = Point::new([lon0 + lon, lat]);
        for map in maps {
            let map = map.unwrap();
            let back = map.unproject(map.project(p).unwrap()).unwrap();
            prop_assert!(gap(back, p) < 1e-4, "{map:?}: {back:?}");
        }
    }

    /// Small squares stay squares, with the scale that each method promises.
    #[test]
    fn conformal_maps_keep_angles(lat0 in 5.0..50.0, (lon, lat) in (-20.0..20.0, -60.0..60.0)) {
        let earth = Ellipsoid::INTERNATIONAL_1924;
        let geodesic = Geodesic::new(&earth);
        let origin = Origin { latitude: lat0, ..Origin::default() };
        let center = Point::new([lon, lat]);
        let maps = [
            Projection::mercator(&earth, Origin::default()).unwrap(),
            Projection::transverse_mercator(&earth, origin).unwrap(),
            Projection::lambert(&earth, origin).unwrap(),
        ];
        for map in maps {
            let side = |azimuth: f64| {
                let ends = [azimuth, azimuth + 180.0]
                    .map(|a| map.project(geodesic.direct(center, a, 10.0).unwrap().0).unwrap());
                ends[0] - ends[1]
            };
            let (north, east) = (side(0.0), side(90.0));
            prop_assert!((north.norm() / east.norm() - 1.0).abs() < 1e-7);
            prop_assert!(north.dot(east).abs() < 1e-7 * north.norm() * east.norm());
            prop_assert!(north.x() * east.y() < north.y() * east.x());
        }
    }
}
