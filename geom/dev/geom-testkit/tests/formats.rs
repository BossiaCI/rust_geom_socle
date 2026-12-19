// SPDX-License-Identifier: MIT OR Apache-2.0
//! Writing then reading, or converting and back, gives the same thing (ADR-005, ADR-011).

use geom_core::Geometry;
use geom_geo::GeoGeometry;
use geom_io::geo_types::{FromGeoTypes, ToGeoTypes};
use geom_io::{Feature, Value, geojson, wkb};
use geom_testkit::{geo_geometry, geometry};
use proptest::collection::vec;
use proptest::prelude::*;

/// Every bit of the coordinates, so that NaN equals itself and 0 differs from −0.
type Bits = (String, Option<Vec<u64>>, Option<Vec<u64>>);

fn bits(geometry: &GeoGeometry<f64>) -> Bits {
    let list = |list: Option<&[f64]>| list.map(|l| l.iter().map(|x| x.to_bits()).collect());
    // `Debug` gives the shortest text that identifies each number, and the sign of zero.
    (
        format!("{:?}", geometry.planar()),
        list(geometry.z()),
        list(geometry.m()),
    )
}

/// Gives the first altitude of each ring to its last point, as GeoJSON wants.
fn close_rings(geometry: &Geometry<f64>, z: &mut &mut [f64]) {
    let mut skip = |count: usize, is_ring: bool| {
        let (part, rest) = core::mem::take(z).split_at_mut(count);
        if let ([first, .., last], true) = (part, is_ring) {
            *last = *first;
        }
        *z = rest;
    };
    let mut polygon = |p: &geom_core::Polygon<f64>| {
        p.rings().iter().for_each(|r| skip(r.points().len(), true));
    };
    match geometry {
        Geometry::Polygon(g) => polygon(g),
        Geometry::MultiPolygon(g) => g.0.iter().for_each(polygon),
        Geometry::GeometryCollection(g) => g.0.iter().for_each(|g| close_rings(g, z)),
        _ => {
            let mut count = 0;
            geometry.for_each_point(&mut |_| count += 1);
            skip(count, false);
        }
    }
}

fn value() -> impl Strategy<Value = Value> {
    let number = proptest::num::f64::NORMAL | proptest::num::f64::SUBNORMAL;
    let simple = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<i64>().prop_map(Value::Integer),
        number.prop_map(Value::Number),
        any::<String>().prop_map(Value::Text),
    ];
    simple.prop_recursive(3, 12, 4, |inner| {
        prop_oneof![
            vec(inner.clone(), 0..4).prop_map(Value::List),
            vec((any::<String>(), inner), 0..4).prop_map(Value::Map),
        ]
    })
}

proptest! {
    #[test]
    fn wkb_round_trip(geometry in geo_geometry(), srid in any::<Option<u32>>(), big in any::<bool>()) {
        let order = if big { wkb::ByteOrder::BigEndian } else { wkb::ByteOrder::LittleEndian };
        let (iso, none) = wkb::read(&wkb::write(&geometry, order)?)?;
        prop_assert_eq!((bits(&iso), none), (bits(&geometry), None));
        let (ewkb, read_srid) = wkb::read(&wkb::write_ewkb(&geometry, srid, order)?)?;
        prop_assert_eq!((bits(&ewkb), read_srid), (bits(&geometry), srid));
    }

    /// Cut or changed bytes give an error or another geometry, never a panic.
    #[test]
    fn damaged_wkb(
        geometry in geo_geometry(),
        cut in any::<prop::sample::Index>(),
        changes in vec((any::<prop::sample::Index>(), any::<u8>()), 0..4),
    ) {
        let mut bytes = wkb::write_ewkb(&geometry, Some(1), wkb::ByteOrder::BigEndian)?;
        prop_assert!(wkb::read(&bytes[..cut.index(bytes.len())]).is_err());
        for (place, byte) in changes {
            let place = place.index(bytes.len());
            bytes[place] = byte;
        }
        let _ = wkb::read(&bytes);
    }

    #[test]
    fn geojson_round_trip(
        content in vec((
            prop::option::of(geo_geometry()),
            prop::option::of(prop_oneof![
                any::<i64>().prop_map(Value::Integer),
                any::<String>().prop_map(Value::Text),
            ]),
            vec((any::<String>(), value()), 0..4),
        ), 0..4),
    ) {
        let features: Vec<_> = content.into_iter().map(|(geometry, id, properties)| {
            let geometry = geometry.map(|g| {
                let (planar, z, _) = g.into_parts();
                // GeoJSON does not say that a geometry has Z if no point has one.
                let z = z.map(|mut z| {
                    close_rings(&planar, &mut &mut z[..]);
                    z
                });
                let z = z.filter(|z| z.iter().any(|z| !z.is_nan()));
                GeoGeometry::new(planar, z, None).expect("one per point")
            });
            Feature { id, geometry, properties }
        }).collect();
        let read = geojson::read(&geojson::write(&features)?)?;
        prop_assert_eq!(read.len(), features.len());
        for (a, b) in read.iter().zip(&features) {
            prop_assert_eq!(a.geometry.as_ref().map(bits), b.geometry.as_ref().map(bits));
            prop_assert_eq!((&a.id, &a.properties), (&b.id, &b.properties));
        }
    }
}

proptest! {
    #[test]
    fn geo_types_round_trip(geometry in geometry()) {
        prop_assert_eq!(Geometry::from_geo_types(geometry.to_geo_types())?, geometry);
    }
}
