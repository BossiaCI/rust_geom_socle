// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading and writing WKT. The round trip of random geometries is in `geom-testkit`.
#![cfg(feature = "wkt")]
#![allow(clippy::std_instead_of_core, clippy::unwrap_used)] // Test code.

use std::error::Error as _;

use geom_core::{Geometry, Point};
use geom_io::{Error, WktProblem, wkt};

/// Texts in the form that the writer produces.
const CANONICAL: &[&str] = &[
    "POINT (1 -2.5)",
    "POINT (-0 0.1)",
    "LINESTRING EMPTY",
    "LINESTRING (0 0, 1 1, 2 0)",
    "POLYGON EMPTY",
    "POLYGON ((0 0, 4 0, 4 4, 0 0), (1 1, 2 1, 2 2, 1 1))",
    "MULTIPOINT EMPTY",
    "MULTIPOINT ((0 0), (1 2))",
    "MULTILINESTRING ((0 0, 1 1), EMPTY)",
    "MULTIPOLYGON (((0 0, 4 0, 4 4, 0 0)), EMPTY, ((9 9, 10 9, 9 10, 9 9)))",
    "GEOMETRYCOLLECTION (POINT (1 2), GEOMETRYCOLLECTION (LINESTRING (0 0, 1 1)), POINT (3 4))",
    "GEOMETRYCOLLECTION EMPTY",
];

#[test]
fn round_trip() {
    for text in CANONICAL {
        assert_eq!(wkt::write(&wkt::read::<f64>(text).unwrap()), *text);
    }
}

#[test]
fn accepts_other_spellings() {
    let expected = wkt::read::<f64>("MULTIPOINT ((0 0), (1000 2))").unwrap();
    for text in [
        "multipoint(0 0,1e3 2)",
        " MultiPoint\n( (+0 0) ,\t( 1000. 2 ) ) ",
    ] {
        assert_eq!(wkt::read(text), Ok(expected.clone()), "{text}");
    }
}

#[test]
fn rejects_invalid_texts() {
    use WktProblem::{
        EmptyPoint, Expected, ExpectedNumber, TrailingText, UnknownGeometry, UnsupportedDimension,
    };
    let cases = [
        ("", 0, UnknownGeometry),
        ("CIRCLE (0 0)", 0, UnknownGeometry),
        ("POINT", 5, Expected('(')),
        ("POINT (1", 8, ExpectedNumber),
        ("POINT (1,2)", 8, ExpectedNumber),
        ("POINT (1 2", 10, Expected(')')),
        ("POINT (nan 2)", 7, ExpectedNumber),
        ("POINT (1 inf)", 9, ExpectedNumber),
        ("POINT (1 1e999)", 9, ExpectedNumber),
        ("POINT (1 2) x", 12, TrailingText),
        ("POINT (1 2 3)", 11, UnsupportedDimension),
        ("POINT Z (1 2 3)", 6, UnsupportedDimension),
        ("LINESTRING zm EMPTY", 11, UnsupportedDimension),
        ("POINT EMPTY", 6, EmptyPoint),
        ("MULTIPOINT (1 2, EMPTY)", 17, EmptyPoint),
        ("LINESTRING (0 0, 1 1,)", 21, ExpectedNumber),
        ("POINT (é 2)", 7, ExpectedNumber),
    ];
    for (text, position, problem) in cases {
        assert_eq!(
            wkt::read::<f64>(text),
            Err(Error::Wkt { position, problem }),
            "{text}"
        );
    }
}

#[test]
fn reports_why_a_ring_is_invalid() {
    let error = wkt::read::<f64>("POLYGON ((0 0, 1 0, 1 1, 0 1))").unwrap_err();
    assert!(error.source().is_some());
    assert_eq!(
        error.to_string(),
        "WKT, byte 9: the last point of a ring must equal the first one"
    );
}

#[test]
fn deep_nesting_is_an_error_not_a_crash() {
    let text = "GEOMETRYCOLLECTION (".repeat(100_000);
    let error = wkt::read::<f64>(&text).unwrap_err();
    assert!(matches!(
        error,
        Error::Wkt {
            problem: WktProblem::TooDeep,
            ..
        }
    ));
}

#[test]
fn rounds_to_single_precision() {
    let expected = Geometry::from(Point::new([0.1_f32, 16_777_216.0]));
    assert_eq!(wkt::read::<f32>("POINT (0.1 16777217)"), Ok(expected));
}

#[test]
fn empty_rings_are_skipped() {
    let canonical = |text| wkt::read::<f64>(text).map(|g| wkt::write(&g));
    let triangle = "POLYGON ((0 0, 1 0, 1 1, 0 0))";
    assert_eq!(
        canonical("POLYGON ((0 0, 1 0, 1 1, 0 0), EMPTY)"),
        Ok(triangle.into())
    );
    assert_eq!(
        canonical("POLYGON (EMPTY, EMPTY)"),
        Ok("POLYGON EMPTY".into())
    );
    assert!(canonical("POLYGON (EMPTY, (0 0, 1 0, 1 1, 0 0))").is_err());
}
