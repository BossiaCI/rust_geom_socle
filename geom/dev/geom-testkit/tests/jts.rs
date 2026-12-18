// SPDX-License-Identifier: MIT OR Apache-2.0
//! Results of `geom-algo` against the JTS test suite, which GEOS shares.
#![allow(clippy::unwrap_used)] // Test code.

use geom_algo::{Validate, triangulate};
use geom_core::{Area, Geometry};
use geom_io::{Error, WktProblem, wkt};
use geom_testkit::jts;

const FILES: &[&str] = &[
    "general/TestValid.xml",
    "general/TestValid2.xml",
    "general/TestValid2-big.xml",
    "misc/TestInvalidA.xml",
    "misc/TestValid.xml",
];

/// Validity, or `None` if our types cannot represent the geometry.
fn is_valid(text: &str) -> Option<bool> {
    // The validity of a ring alone is that of a polygon with this ring.
    let text = match text.strip_prefix("LINEARRING") {
        Some(ring) if ring.trim() == "EMPTY" => "POLYGON EMPTY".into(),
        Some(ring) => format!("POLYGON ({ring})"),
        None => text.to_owned(),
    };
    match wkt::read::<f64>(&text) {
        Ok(geometry) => Some(geometry.is_valid()),
        Err(Error::Wkt {
            problem: WktProblem::EmptyPoint,
            ..
        }) => None,
        // Rings that are open or too short, and NaN, do not even reach `validate`.
        Err(_) => Some(false),
    }
}

#[test]
fn validity() {
    let Some(cases) = jts::cases(FILES, "isValid") else {
        eprintln!("skipped: run scripts/fetch-data jts");
        return;
    };
    let mut differences = Vec::new();
    let (mut valid, mut invalid, mut unsupported) = (0, 0, 0);
    for case in &cases {
        let expected = case.expected == "true";
        match is_valid(&case.a) {
            None => unsupported += 1,
            Some(actual) => {
                *(if expected { &mut valid } else { &mut invalid }) += 1;
                if actual != expected {
                    differences.push((expected, &case.name, &case.a));
                }
            }
        }
    }
    println!("{valid} valid, {invalid} invalid, {unsupported} not supported");
    for (expected, name, text) in &differences {
        println!("expected {expected}: {name}\n{text}");
    }
    assert!(valid > 700 && invalid > 100);
    assert_eq!(differences.len(), 0);
}

/// Real polygons with touching holes.
#[test]
fn triangulation_of_valid_polygons() {
    let Some(cases) = jts::cases(FILES, "isValid") else {
        eprintln!("skipped: run scripts/fetch-data jts");
        return;
    };
    let mut count = 0;
    for case in cases.iter().filter(|case| case.expected == "true") {
        let polygons = match wkt::read::<f64>(&case.a) {
            Ok(Geometry::Polygon(g)) => vec![g],
            Ok(Geometry::MultiPolygon(g)) => g.0,
            _ => continue,
        };
        for polygon in polygons.iter().filter(|p| p.exterior().is_some()) {
            let mesh = triangulate(polygon).unwrap_or_else(|e| panic!("{e}: {}", case.name));
            let error = (mesh.area() - polygon.area()).abs();
            assert!(error <= 1e-12 * polygon.area(), "{}", case.name);
            count += 1;
        }
    }
    assert!(count > 200);
}
