// SPDX-License-Identifier: MIT OR Apache-2.0
//! Test generators, JTS test-suite runner, normalized comparison (development tool).
//!
//! Milestone(s): J3, J6. Development crate, not published, uses `std`.
//!
//! The generators are `proptest` strategies. Every polygon is valid: no crossing, holes
//! inside.
#![allow(clippy::expect_used, clippy::missing_panics_doc)] // Test code.

pub mod jts;

use core::f64::consts::TAU;
use std::io::{ErrorKind, Read as _};
use std::path::PathBuf;
use std::{env, fs};

use geom_core::{
    Geometry, GeometryCollection, LineString, LinearRing, MultiLineString, MultiPoint,
    MultiPolygon, Point, Point2, Polygon, Vector,
};
use geom_geo::GeoGeometry;
use proptest::collection::vec;
use proptest::prelude::*;

/// Content of a file that `scripts/fetch-data` downloads, decompressed if its name ends with
/// `.gz`; or `None` if it is not there.
///
/// With the `GEOM_REQUIRE_DATA` environment variable, a missing file is an error: for CI.
#[must_use]
pub fn read_data(path: &str) -> Option<Vec<u8>> {
    let cache = env::var_os("GEOM_DATA_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/cache"),
        PathBuf::from,
    );
    let bytes = match fs::read(cache.join(path)) {
        Err(e) if e.kind() == ErrorKind::NotFound && env::var_os("GEOM_REQUIRE_DATA").is_none() => {
            return None;
        }
        bytes => bytes.expect("a file downloaded by scripts/fetch-data"),
    };
    if !path.ends_with(".gz") {
        return Some(bytes);
    }
    let mut content = Vec::new();
    let mut decoder = flate2::read::GzDecoder::new(&bytes[..]);
    decoder.read_to_end(&mut content).expect("a gzip file");
    Some(content)
}

/// Point with coordinates between −size and size.
pub fn point(size: f64) -> impl Strategy<Value = Point2<f64>> {
    (-size..=size, -size..=size).prop_map(|(x, y)| Point::new([x, y]))
}

/// Ring around a center, from a radius and a shift of the angle (0 to 1) per point.
#[allow(clippy::cast_precision_loss)]
fn ring(center: Point2<f64>, scale: f64, points: &[(f64, f64)]) -> LinearRing<f64> {
    let step = TAU / points.len() as f64;
    let place = |(i, (radius, shift)): (usize, &(f64, f64))| {
        // Angles stay in increasing order, less than half a turn apart: no crossing.
        let (sin, cos) = (step * (i as f64 + 0.8 * shift)).sin_cos();
        center + Vector::new([cos, sin]) * (radius * scale)
    };
    let points = points.iter().enumerate().map(place).collect();
    LinearRing::from_open(points).expect("at least 4 points")
}

/// Star-shaped polygon with 4 to 40 corners, counterclockwise, of radius 1 to 10. Returned
/// with a point from which all its corners are visible.
pub fn star() -> impl Strategy<Value = (Point2<f64>, Polygon<f64>)> {
    (point(100.0), vec((1.0..10.0, 0.0..1.0), 4..=40))
        .prop_map(|(center, points)| (center, Polygon::new(ring(center, 1.0, &points), vec![])))
}

/// Star-shaped polygon, whose hole is a smaller copy of the outer ring.
pub fn star_with_hole() -> impl Strategy<Value = Polygon<f64>> {
    (point(100.0), vec((1.0..10.0, 0.0..1.0), 4..=40), 0.1..0.9).prop_map(|(c, points, scale)| {
        Polygon::new(
            ring(c, 1.0, &points),
            vec![ring(c, scale, &points).reversed()],
        )
    })
}

/// Polygon with up to 9 separate holes, star-shaped.
pub fn many_holes() -> impl Strategy<Value = Polygon<f64>> {
    let exterior = vec((8.0..10.0, 0.0..1.0), 12..=40);
    let hole = (any::<bool>(), vec((0.1..1.4, 0.0..1.0), 4..=10));
    (point(100.0), exterior, vec(hole, 9)).prop_map(|(center, exterior, holes)| {
        // One hole at most per cell of a 3 × 3 grid, which is inside the outer ring.
        let cells = (0..3).flat_map(|x| {
            (0..3).map(move |y| [3.0 * f64::from(x) - 3.0, 3.0 * f64::from(y) - 3.0])
        });
        let holes = cells.zip(&holes).filter(|(_, (exists, _))| *exists);
        let holes =
            holes.map(|(cell, (_, hole))| ring(center + Vector::new(cell), 1.0, hole).reversed());
        Polygon::new(ring(center, 1.0, &exterior), holes.collect())
    })
}

/// Nearly regular polygon: convex, up to slight dents.
pub fn nearly_convex() -> impl Strategy<Value = Polygon<f64>> {
    (point(100.0), vec((9.99..10.0, 0.0..0.1), 4..=40))
        .prop_map(|(center, points)| Polygon::new(ring(center, 1.0, &points), vec![]))
}

/// Valid polygon of any kind.
pub fn polygon() -> impl Strategy<Value = Polygon<f64>> {
    prop_oneof![
        star().prop_map(|(_, p)| p),
        star_with_hole(),
        many_holes(),
        nearly_convex()
    ]
}

/// Simple star-shaped polygon whose corners have integer coordinates up to `size`.
pub fn integer_star(size: i64) -> impl Strategy<Value = Polygon<i64>> {
    let wide = |a: [i64; 2]| a.map(i128::from);
    let cross = move |a, b| {
        let ([ax, ay], [bx, by]) = (wide(a), wide(b));
        ax * by - ay * bx
    };
    let dot = move |a, b: [i64; 2]| cross(a, [-b[1], b[0]]);
    vec([-size..=size, -size..=size], 4..=30)
        .prop_map(move |mut points| {
            // Around the origin, by angle, with one point per direction.
            points.retain(|p| *p != [0, 0]);
            let is_below = |p: &[i64; 2]| p[1] < 0 || (p[1] == 0 && p[0] < 0);
            points.sort_by(|a, b| {
                is_below(a)
                    .cmp(&is_below(b))
                    .then_with(|| 0.cmp(&cross(*a, *b)))
            });
            points.dedup_by(|a, b| cross(*a, *b) == 0 && dot(*a, *b) > 0);
            points
        })
        .prop_filter_map("the origin is not inside", move |points| {
            let next = points.iter().cycle().skip(1);
            let turns_left = points.iter().zip(next).all(|(a, b)| cross(*a, *b) > 0);
            let ring = LinearRing::from_open(points.into_iter().map(Point::new).collect()).ok()?;
            turns_left.then(|| Polygon::new(ring, vec![]))
        })
}

/// Geometry of any type, empty ones included, with collections nested twice at most.
pub fn geometry() -> impl Strategy<Value = Geometry<f64>> {
    // All finite numbers, not only those of a reasonable size.
    let any_point = || {
        let x = || {
            proptest::num::f64::NORMAL | proptest::num::f64::SUBNORMAL | proptest::num::f64::ZERO
        };
        (x(), x()).prop_map(|(x, y)| Point::new([x, y]))
    };
    let line = move || {
        vec(any_point(), 2..6).prop_map(|points| LineString::new(points).expect("enough points"))
    };
    let line = move || prop_oneof![9 => line(), 1 => Just(LineString::new(vec![]).expect("empty"))];
    let any_polygon = || prop_oneof![9 => polygon(), 1 => Just(Polygon::empty())];
    let simple = prop_oneof![
        any_point().prop_map(Geometry::from),
        line().prop_map(Geometry::from),
        any_polygon().prop_map(Geometry::from),
        vec(any_point(), 0..4).prop_map(|g| MultiPoint(g).into()),
        vec(line(), 0..4).prop_map(|g| MultiLineString(g).into()),
        vec(any_polygon(), 0..4).prop_map(|g| MultiPolygon(g).into()),
    ];
    simple.prop_recursive(2, 12, 4, |inner| {
        vec(inner, 0..4).prop_map(|g| GeometryCollection(g).into())
    })
}

/// Geometry of any type, with or without Z and M. Some of them are NaN.
pub fn geo_geometry() -> impl Strategy<Value = GeoGeometry<f64>> {
    let number = || {
        prop_oneof![
            9 => proptest::num::f64::NORMAL | proptest::num::f64::ZERO,
            1 => Just(f64::NAN),
        ]
    };
    (
        geometry(),
        any::<[bool; 2]>(),
        vec([number(), number()], 1..50),
    )
        .prop_map(|(planar, [has_z, has_m], numbers)| {
            let mut count = 0;
            planar.for_each_point(&mut |_| count += 1);
            let list = |i: usize| numbers.iter().cycle().take(count).map(|n| n[i]).collect();
            let (z, m) = (has_z.then(|| list(0)), has_m.then(|| list(1)));
            GeoGeometry::new(planar, z, m).expect("one per point")
        })
}
