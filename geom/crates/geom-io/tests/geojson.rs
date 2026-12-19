// SPDX-License-Identifier: MIT OR Apache-2.0
//! GeoJSON texts to accept and to refuse.
#![cfg(feature = "geojson")]
#![allow(clippy::float_cmp, clippy::panic, clippy::unwrap_used)] // Test code.

use geom_core::{Geometry, GeometryCollection, LineString, Point};
use geom_geo::{Dims, GeoGeometry};
use geom_io::{Error, Feature, GeoJsonProblem, Value, geojson};

fn geometry(text: &str) -> GeoGeometry<f64> {
    let [feature] = &geojson::read(text).unwrap()[..] else {
        panic!("one feature expected");
    };
    feature.geometry.clone().unwrap()
}

/// Example of RFC 7946, §1.5.
#[test]
fn example_of_the_rfc() {
    let text = r#"{
       "type": "FeatureCollection",
       "features": [{
           "type": "Feature",
           "geometry": {"type": "Point", "coordinates": [102.0, 0.5]},
           "properties": {"prop0": "value0"}
       }, {
           "type": "Feature",
           "geometry": {
               "type": "LineString",
               "coordinates": [[102.0, 0.0], [103.0, 1.0], [104.0, 0.0], [105.0, 1.0]]
           },
           "properties": {"prop0": "value0", "prop1": 0.0}
       }, {
           "type": "Feature",
           "geometry": {
               "type": "Polygon",
               "coordinates": [
                   [[100.0, 0.0], [101.0, 0.0], [101.0, 1.0], [100.0, 1.0], [100.0, 0.0]]
               ]
           },
           "properties": {"prop0": "value0", "prop1": {"this": "that"}}
       }]
    }"#;
    let features = geojson::read(text).unwrap();
    assert_eq!(features.len(), 3);
    assert_eq!(features[1].property("prop1"), Some(&Value::Number(0.0)));
    let nested = Value::Map(vec![("this".into(), Value::Text("that".into()))]);
    assert_eq!(features[2].property("prop1"), Some(&nested));
    assert_eq!(
        geojson::read(&geojson::write(&features).unwrap()).unwrap(),
        features
    );
}

#[test]
fn written_text() {
    let line = LineString::new(vec![Point::new([0.5, -1.0]), Point::new([2.0, 1e-7])]).unwrap();
    let collection = GeometryCollection(vec![line.into(), Point::new([0.0, 0.0]).into()]);
    let z = vec![10.0, f64::NAN, 3.5];
    let feature = Feature {
        id: Some(Value::Integer(7)),
        geometry: Some(GeoGeometry::new(collection.into(), Some(z), None).unwrap()),
        properties: vec![
            ("z".into(), Value::Text("a \"quoted\"\n".into())),
            ("a".into(), Value::Number(1.0)),
        ],
    };
    let expected = r#"{"type":"FeatureCollection","features":[
{"type":"Feature","id":7,"geometry":{"type":"GeometryCollection","geometries":[{"type":"LineString","coordinates":[[0.5,-1,10],[2,0.0000001]]},{"type":"Point","coordinates":[0,0,3.5]}]},"properties":{"z":"a \"quoted\"\n","a":1.0}}
]}
"#;
    assert_eq!(geojson::write(&[feature]).unwrap(), expected);
}

#[test]
fn altitudes() {
    let line = geometry(r#"{"type":"LineString","coordinates":[[0,0],[1,1,5],[2,2,6,7]]}"#);
    let z = line.z().unwrap();
    assert!(z[0].is_nan()); // Missing.
    assert_eq!(z[1..], [5.0, 6.0]); // The fourth number is ignored.
    let line = geometry(r#"{"type":"LineString","coordinates":[[0,0],[1,1]]}"#);
    assert_eq!(line.dims(), Dims::Xy);
}

#[test]
fn unusual_texts() {
    let empty = geometry(r#"{"coordinates":[],"type":"Polygon"}"#);
    assert!(matches!(empty.planar(), Geometry::Polygon(p) if p.exterior().is_none()));
    let [feature] = &geojson::read(r#"{"type":"Feature","id":"x"}"#).unwrap()[..] else {
        panic!("one feature expected");
    };
    assert_eq!((&feature.geometry, feature.properties.len()), (&None, 0));
    let empty = r#"{"type":"FeatureCollection","features":[]}"#;
    assert!(geojson::read(empty).unwrap().is_empty());
    let text = r#"{"type":"Feature","geometry":null,"properties":{"n":18446744073709551615}}"#;
    let features = geojson::read(text).unwrap();
    assert_eq!(
        features[0].property("n"),
        Some(&Value::Number(18_446_744_073_709_551_615.0))
    );
}

#[test]
fn refused_texts() {
    use GeoJsonProblem::*;
    let refused = |text: &str| match geojson::read(text) {
        Err(Error::GeoJson { feature, problem }) => (feature, problem),
        other => panic!("{text}: {other:?}"),
    };
    for (text, expected) in [
        ("", Syntax { line: 1, column: 0 }),
        (
            "{\n  \"type\": oops }",
            Syntax {
                line: 2,
                column: 11,
            },
        ),
        ("[]", UnexpectedType),
        ("{}", UnexpectedType),
        (r#"{"type":"Circle"}"#, UnexpectedType),
        (r#"{"type":"FeatureCollection"}"#, InvalidMember("features")),
        (
            r#"{"type":"GeometryCollection"}"#,
            InvalidMember("geometries"),
        ),
        (r#"{"type":"LineString"}"#, InvalidMember("coordinates")),
        (r#"{"type":"Point","coordinates":[]}"#, EmptyPoint),
        (r#"{"type":"Point","coordinates":[1]}"#, InvalidPosition),
        (r#"{"type":"Point","coordinates":[1,"2"]}"#, InvalidPosition),
        (
            r#"{"type":"Point","coordinates":[1,2,null]}"#,
            InvalidPosition,
        ),
        (
            r#"{"type":"Feature","geometry":1}"#,
            InvalidMember("geometry"),
        ),
        (
            r#"{"type":"Feature","properties":[]}"#,
            InvalidMember("properties"),
        ),
        (r#"{"type":"Feature","id":true}"#, InvalidMember("id")),
    ] {
        assert_eq!(refused(text), (0, expected), "{text}");
    }
    let second = r#"{"type":"FeatureCollection","features":[{"type":"Feature"},
        {"type":"Feature","geometry":{"type":"LineString","coordinates":[[0,0]]}}]}"#;
    assert!(matches!(refused(second), (1, InvalidGeometry(_))));
    // Rounds to infinity; nested too deeply.
    assert!(matches!(
        refused(r#"{"type":"Point","coordinates":[1e999,0]}"#),
        (0, Syntax { .. })
    ));
    assert!(matches!(refused(&"[".repeat(100_000)), (0, Syntax { .. })));
}

#[test]
fn refused_geometries() {
    let write = |x: f64, z: Option<f64>, m: Option<f64>| {
        let point = Geometry::from(Point::new([x, 0.0]));
        let geometry = GeoGeometry::new(point, z.map(|z| vec![z]), m.map(|m| vec![m])).unwrap();
        let feature = Feature {
            id: None,
            geometry: Some(geometry),
            properties: vec![],
        };
        match geojson::write(&[feature]) {
            Err(Error::GeoJson { problem, .. }) => Some(problem),
            _ => None,
        }
    };
    assert_eq!(write(1.0, Some(2.0), None), None);
    assert_eq!(write(f64::NAN, None, None), Some(GeoJsonProblem::NotFinite));
    assert_eq!(
        write(1.0, Some(f64::INFINITY), None),
        Some(GeoJsonProblem::NotFinite)
    );
    assert_eq!(
        write(1.0, None, Some(1.0)),
        Some(GeoJsonProblem::UnsupportedMeasure)
    );
}

/// RFC 7946, §3.1.6: the first and last positions are identical, altitude included.
#[test]
fn altitudes_of_rings() {
    let open = Some(GeoJsonProblem::InvalidGeometry(
        geom_core::Error::RingNotClosed,
    ));
    for (first, last, expected) in [
        (",1", ",1", None),
        ("", "", None),
        (",1", ",9", open),
        (",1", "", open),
        ("", ",1", open),
    ] {
        let ring = format!("[[0,0{first}],[1,0,2],[0,1,3],[0,0{last}]]");
        let text = format!(r#"{{"type":"Polygon","coordinates":[{ring}]}}"#);
        match geojson::read(&text) {
            Ok(features) => {
                assert_eq!(expected, None, "{text}");
                geojson::write(&features).unwrap();
            }
            Err(Error::GeoJson { problem, .. }) => assert_eq!(Some(problem), expected, "{text}"),
            Err(e) => panic!("{e}"),
        }
    }
    // The second ring only, after a closed one.
    let ring = |x: f64| {
        let points = [[x, 0.0], [x + 1.0, 0.0], [x, 1.0], [x, 0.0]].map(Point::new);
        geom_core::LinearRing::new(points.to_vec()).unwrap()
    };
    let polygon = geom_core::Polygon::new(ring(0.0), vec![ring(5.0)]);
    let z = vec![1.0, 2.0, 3.0, 1.0, 4.0, 2.0, 3.0, 1.0];
    let feature = Feature {
        id: None,
        geometry: Some(GeoGeometry::new(polygon.into(), Some(z), None).unwrap()),
        properties: vec![],
    };
    assert!(matches!(
        geojson::write(&[feature]),
        Err(Error::GeoJson { problem, .. }) if Some(problem) == open
    ));
}

/// What is read can be written, and what is written can be read.
#[test]
fn nesting() {
    let is_readable = |text: &str| match geojson::read(text) {
        Ok(features) => {
            let written = geojson::write(&features).unwrap();
            assert_eq!(geojson::read(&written).unwrap(), features);
            true
        }
        Err(_) => false,
    };
    let lists = |n: usize| "[".repeat(n) + &"]".repeat(n);
    let feature = |n| format!(r#"{{"type":"Feature","properties":{{"a":{}}}}}"#, lists(n));
    let collection = |n| {
        format!(
            r#"{{"type":"FeatureCollection","features":[{}]}}"#,
            feature(n)
        )
    };
    assert!(is_readable(&feature(123)) && is_readable(&collection(123)));
    assert!(!is_readable(&feature(124)) && !is_readable(&collection(124)));

    // Two levels each, and two for the point.
    let geometry = |n: usize| {
        let start = r#"{"type":"GeometryCollection","geometries":["#.repeat(n);
        start + r#"{"type":"Point","coordinates":[0,0]}"# + &"]}".repeat(n)
    };
    assert!(is_readable(&geometry(61)) && !is_readable(&geometry(62)));

    let mut planar = Geometry::from(Point::new([0.0, 0.0]));
    let mut value = Value::Null;
    for depth in 1..200 {
        planar = GeometryCollection(vec![planar]).into();
        value = Value::List(vec![value]);
        for (geometry, value, limit) in [
            (Some(planar.clone().into()), Value::Null, 61),
            (None, value.clone(), 123),
        ] {
            let feature = Feature {
                id: None,
                geometry,
                properties: vec![("a".into(), value)],
            };
            match geojson::write(&[feature]) {
                Ok(text) => assert!(depth <= limit && is_readable(&text)),
                Err(Error::GeoJson { problem, .. }) => {
                    assert!(depth > limit && problem == GeoJsonProblem::TooDeep);
                }
                Err(e) => panic!("{e}"),
            }
        }
    }
}
