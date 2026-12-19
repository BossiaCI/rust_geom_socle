// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bytes written by PostGIS, and bytes to refuse.
#![cfg(feature = "wkb")]
#![allow(clippy::panic, clippy::unwrap_used)] // Test code.

use geom_core::{Geometry, GeometryCollection, MultiPoint, Point};
use geom_geo::{Dims, GeoGeometry};
use geom_io::{Error, WkbProblem, wkb};

fn bytes(hex: &str) -> Vec<u8> {
    let digits: Vec<u8> = hex.bytes().filter(|c| *c != b' ').collect();
    let byte = |pair: &[u8]| u8::from_str_radix(str::from_utf8(pair).unwrap(), 16).unwrap();
    digits.chunks(2).map(byte).collect()
}

fn problem(hex: &str) -> (usize, WkbProblem) {
    match wkb::read(&bytes(hex)) {
        Err(Error::Wkb { position, problem }) => (position, problem),
        other => panic!("{other:?}"),
    }
}

const ONE: &str = "000000000000F03F";
const TWO: &str = "0000000000000040";

#[test]
fn known_bytes() {
    let point = Geometry::from(Point::new([1.0, 2.0]));
    let z = GeoGeometry::new(point.clone(), Some(vec![3.0]), None).unwrap();
    let zm = GeoGeometry::new(point.clone(), Some(vec![3.0]), Some(vec![4.0])).unwrap();
    let m = GeoGeometry::new(point.clone(), None, Some(vec![4.0])).unwrap();

    // SELECT ST_AsEWKB('SRID=4326;POINT(1 2)'::geometry);
    let ewkb = bytes(&format!("01 01000020 E6100000 {ONE} {TWO}"));
    let flat = point.into();
    assert_eq!(wkb::read(&ewkb).unwrap(), (flat, Some(4326)));
    // ST_AsEWKB('POINT(1 2 3)'), then ST_AsBinary of the same.
    let three = "0000000000000840";
    let four = "0000000000001040";
    for (is_ewkb, hex, expected) in [
        (true, format!("01 01000080 {ONE} {TWO} {three}"), &z),
        (false, format!("01 E9030000 {ONE} {TWO} {three}"), &z),
        (true, format!("01 010000C0 {ONE} {TWO} {three} {four}"), &zm),
        (
            false,
            format!("01 B90B0000 {ONE} {TWO} {three} {four}"),
            &zm,
        ),
        (true, format!("01 01000040 {ONE} {TWO} {four}"), &m),
        (false, format!("01 D1070000 {ONE} {TWO} {four}"), &m),
    ] {
        let bytes = bytes(&hex);
        assert_eq!(
            wkb::read(&bytes).unwrap(),
            (expected.clone(), None),
            "{hex}"
        );
        let order = wkb::ByteOrder::LittleEndian;
        let written = if is_ewkb {
            wkb::write_ewkb(expected, None, order)
        } else {
            wkb::write(expected, order)
        };
        assert_eq!(written.unwrap(), bytes, "{hex}");
    }
    // Big endian, with a little-endian point inside.
    let mixed = format!(
        "00 00000004 00000002 01 01000000 {ONE} {TWO} 00 00000001 3FF0000000000000 4000000000000000"
    );
    let (geometry, _) = wkb::read(&bytes(&mixed)).unwrap();
    let p = Point::new([1.0, 2.0]);
    assert_eq!(*geometry.planar(), MultiPoint(vec![p, p]).into());
    assert_eq!(geometry.dims(), Dims::Xy);
}

#[test]
fn refused_bytes() {
    let nan = "000000000000F87F";
    let infinity = "000000000000F07F";
    let ring = format!("{ONE}{ONE}{TWO}{ONE}{TWO}{TWO}{ONE}{ONE}");
    let no_points = geom_core::Error::TooFewPoints {
        required: 4,
        actual: 0,
    };
    for (hex, expected) in [
        (String::new(), (0, WkbProblem::UnexpectedEnd)),
        ("02".into(), (0, WkbProblem::InvalidByteOrder)),
        ("01 0100".into(), (1, WkbProblem::UnexpectedEnd)),
        ("01 08000000".into(), (1, WkbProblem::UnexpectedType(8))),
        ("01 A10F0000".into(), (1, WkbProblem::UnexpectedType(4001))),
        (
            format!("01 01000000 {ONE}"),
            (13, WkbProblem::UnexpectedEnd),
        ),
        (
            format!("01 01000000 {ONE} {TWO} 00"),
            (21, WkbProblem::TrailingBytes),
        ),
        (
            format!("01 01000000 {nan} {nan}"),
            (5, WkbProblem::EmptyPoint),
        ),
        (
            format!("01 01000000 {ONE} {nan}"),
            (5, WkbProblem::NotFinite),
        ),
        (
            format!("01 01000000 {ONE} {infinity}"),
            (5, WkbProblem::NotFinite),
        ),
        // Four billion points announced, none given.
        (
            "01 02000000 FFFFFFFF".into(),
            (9, WkbProblem::UnexpectedEnd),
        ),
        // A ring without points, alone and after a valid one.
        (
            "01 03000000 01000000 00000000".into(),
            (9, WkbProblem::InvalidGeometry(no_points)),
        ),
        (
            format!("01 03000000 02000000 04000000 {ring} 00000000"),
            (77, WkbProblem::InvalidGeometry(no_points)),
        ),
        // A line in a set of points, then a point with Z.
        (
            "01 04000000 01000000 01 02000000 00000000".into(),
            (10, WkbProblem::UnexpectedType(2)),
        ),
        (
            "01 04000000 01000000 01 E9030000".into(),
            (10, WkbProblem::MixedDimensions),
        ),
        (
            "01 07000000 01000000 ".repeat(40),
            (9 * 33, WkbProblem::TooDeep),
        ),
    ] {
        assert_eq!(problem(&hex), expected, "{hex}");
    }
    let line = format!("01 02000000 01000000 {ONE} {TWO}");
    assert!(matches!(
        problem(&line),
        (5, WkbProblem::InvalidGeometry(_))
    ));
    let open_ring =
        format!("01 03000000 01000000 04000000 {ONE}{ONE}{TWO}{ONE}{TWO}{TWO}{ONE}{TWO}");
    assert!(matches!(
        problem(&open_ring),
        (9, WkbProblem::InvalidGeometry(_))
    ));
}

/// What is written can be read.
#[test]
fn nested_collections() {
    let mut geometry = Geometry::from(Point::new([1.0, 2.0]));
    for depth in 1..40 {
        geometry = GeometryCollection(vec![geometry]).into();
        let geometry = GeoGeometry::from(geometry.clone());
        let order = wkb::ByteOrder::LittleEndian;
        for written in [
            wkb::write(&geometry, order),
            wkb::write_ewkb(&geometry, None, order),
        ] {
            match written {
                Ok(bytes) => {
                    assert!(depth <= 32);
                    assert_eq!(wkb::read(&bytes).unwrap().0, geometry);
                }
                Err(Error::Wkb { problem, .. }) => {
                    assert!(depth > 32 && problem == WkbProblem::TooDeep);
                }
                Err(e) => panic!("{e}"),
            }
        }
    }
}

#[test]
fn srid_of_a_part_is_ignored() {
    let hex = format!("01 04000000 01000000 01 01000020 E6100000 {ONE} {TWO}");
    assert_eq!(wkb::read(&bytes(&hex)).unwrap().1, None);
}
