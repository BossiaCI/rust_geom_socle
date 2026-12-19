// SPDX-License-Identifier: MIT OR Apache-2.0
//! Simplification that keeps the topology: relations are the same before and after.
#![allow(clippy::float_cmp, clippy::unwrap_used)] // Test code.

use geom_algo::{Error, Relate, SimplifyTopology, Validate};
use geom_core::{
    Area, Geometry, GeometryCollection, LineString, LinearRing, Point, Point2, Polygon, Vector,
};
use geom_testkit::{point, polygon};
use proptest::collection::vec;
use proptest::prelude::*;

/// Regions side by side, with jagged borders, and points and lines inside them.
///
/// The regions are the squares of a 3 × 3 grid. A border stays in the square whose diagonal is
/// the straight border, so it meets the others only at its ends.
fn map() -> impl Strategy<Value = Vec<Geometry<f64>>> {
    let border = vec((0.05..0.95_f64, -0.95..0.95_f64), 0..12);
    let cities = vec((0..9_usize, point(0.45)), 0..6);
    (vec(border, 24), vec(0..6_u8, 9), cities).prop_map(|(borders, kinds, cities)| {
        // Along x then along y, from the corner (i, j).
        let path = |i: usize, j: usize, is_up: bool| {
            let number = if is_up { 12 + 4 * j + i } else { 3 * j + i };
            let mut places = borders[number].clone();
            places.sort_by(|a, b| a.0.total_cmp(&b.0));
            places.dedup_by(|a, b| a.0 == b.0);
            let ends = [(0.0, 0.0), (1.0, 0.0)];
            let places = [&ends[..1], &places, &ends[1..]].concat();
            let place = |(t, side): (f64, f64)| {
                let side = side * t.min(1.0 - t);
                let [x, y] = if is_up { [side, t] } else { [t, side] };
                let corner = [i, j].map(|i| f64::from(u8::try_from(i).unwrap()));
                Point::new(corner) + Vector::new([x, y])
            };
            places.into_iter().map(place).collect::<Vec<_>>()
        };
        let mut map: Vec<Geometry<f64>> = Vec::new();
        for (number, kind) in kinds.into_iter().enumerate() {
            let (i, j) = (number % 3, number / 3);
            let mut ring = path(i, j, false);
            ring.extend(path(i + 1, j, true));
            ring.extend(path(i, j + 1, false).into_iter().rev());
            ring.extend(path(i, j, true).into_iter().rev());
            ring.dedup();
            match kind {
                0 => {} // No region here.
                // A road on a border.
                1 => map.push(LineString::new(path(i, j, true)).unwrap().into()),
                _ => map.push(Polygon::new(LinearRing::new(ring).unwrap(), vec![]).into()),
            }
        }
        for (number, place) in cities {
            let [i, j] = [number % 3, number / 3].map(|i| f64::from(u8::try_from(i).unwrap()));
            map.push((place + Vector::new([i + 0.5, j + 0.5])).into());
        }
        map
    })
}

fn relations(map: &[Geometry<f64>]) -> Vec<String> {
    let pairs = map.iter().enumerate();
    let pairs = pairs.flat_map(|(i, a)| map[..i].iter().map(move |b| (a, b)));
    pairs
        .map(|(a, b)| format!("{:?}", a.relate(b).unwrap()))
        .collect()
}

fn count(geometry: &Geometry<f64>) -> usize {
    match geometry {
        Geometry::LineString(g) => g.points().len(),
        Geometry::Polygon(g) => g.rings().iter().map(|r| r.points().len()).sum(),
        Geometry::GeometryCollection(g) => g.0.iter().map(count).sum(),
        _ => 1,
    }
}

proptest! {
    #[test]
    fn maps_keep_their_relations(map in map(), min_area in prop_oneof![0.0..0.02, Just(1e9)]) {
        let before = GeometryCollection(map);
        let after = before.simplify_topology(min_area).unwrap();
        prop_assert_eq!(after.0.len(), before.0.len());
        for g in &after.0 {
            prop_assert_eq!(g.validate(), vec![]);
        }
        prop_assert_eq!(relations(&before.0), relations(&after.0));
        // All that can be removed is removed.
        prop_assert_eq!(&after.simplify_topology(min_area).unwrap(), &after);
    }

    #[test]
    fn polygons_stay_valid(shape in polygon(), min_area in prop_oneof![0.0..5.0, Just(1e9)]) {
        let simple: Polygon<f64> = shape.simplify_topology(min_area).unwrap();
        prop_assert_eq!(simple.validate(), vec![]);
        prop_assert_eq!(simple.rings().len(), shape.rings().len());
        let mut removed = 0;
        for (new, old) in simple.rings().iter().zip(shape.rings()) {
            prop_assert!(new.points().iter().all(|p| old.points().contains(p)));
            removed += old.points().len() - new.points().len();
        }
        let removed = f64::from(u32::try_from(removed).unwrap());
        prop_assert!((simple.area() - shape.area()).abs() <= removed * min_area + 1e-9);
        prop_assert_eq!(&shape.simplify_topology(0.0).unwrap(), &shape);
    }
}

fn line(points: &[[f64; 2]]) -> LineString<f64> {
    LineString::new(points.iter().map(|p| Point2::new(*p)).collect()).unwrap()
}

#[test]
fn unusual_lines() {
    // A line that comes back, and a closed one: the smallest is a triangle.
    let back = line(&[[0.0, 0.0], [1.0, 0.0], [0.0, 0.0]]);
    assert_eq!(back.simplify_topology(10.0).unwrap(), back);
    let square = line(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.0, 0.0]]);
    assert_eq!(square.simplify_topology(10.0).unwrap().points().len(), 4);
    // Repeated and aligned points.
    let flat = line(&[[0.0, 0.0], [1.0, 1.0], [1.0, 1.0], [2.0, 2.0], [3.0, 3.0]]);
    assert_eq!(
        flat.simplify_topology(1e-9).unwrap(),
        line(&[[0.0, 0.0], [3.0, 3.0]])
    );
    let single = line(&[[1.0, 1.0], [1.0, 1.0]]);
    assert_eq!(single.simplify_topology(1.0).unwrap(), single);
    let nan = Point::new([f64::NAN, 0.0]);
    assert_eq!(nan.simplify_topology(1.0), Err(Error::OutsideDomain));
    assert_eq!(flat.simplify_topology(f64::NAN).unwrap(), flat);
    let map = GeometryCollection(vec![square.into(), flat.into()]);
    assert_eq!(
        count(&map.simplify_topology(0.0).unwrap().into()),
        count(&map.into())
    );
}

/// A line that goes to a city and back does not lose it.
#[test]
fn flat_corners() {
    let road = line(&[[0.0, 0.0], [10.0, 0.0], [5.0, 0.0], [5.0, 5.0]]);
    let city = Point::new([8.0, 0.0]);
    let map = GeometryCollection(vec![road.clone().into(), city.into()]);
    assert_eq!(map.simplify_topology(1.0).unwrap(), map);
    assert_eq!(road.simplify_topology(1.0).unwrap().points().len(), 3);
}

/// A corner that another point blocks is removed after this point.
#[test]
fn corners_wait() {
    // The small zigzag inside the large corner is removed first, or not at all.
    let map = |middle: f64| {
        GeometryCollection(vec![
            line(&[[0.0, 0.0], [5.0, 2.0], [10.0, 0.0]]).into(),
            line(&[[3.0, -5.0], [5.0, middle], [7.0, -5.0]]).into(),
        ])
    };
    let simple = map(1.0).simplify_topology(100.0).unwrap();
    assert_eq!(count(&simple.into()), 4);
    let simple = map(1.0).simplify_topology(11.0).unwrap();
    assert_eq!(count(&simple.into()), 6);
}

/// The corner of a line is on the side of another one, which has no point there.
#[test]
fn contacts_stay() {
    let line = |points: &[[f64; 2]]| {
        LineString::new(points.iter().map(|p| Point::new(*p)).collect()).unwrap()
    };
    let roof = line(&[[0.0, 0.0], [0.5, 0.6], [1.0, 1.0], [2.0, 0.0]]);
    let beam = line(&[[0.0, 1.0], [2.0, 1.0]]);
    let map = GeometryCollection(vec![roof.into(), beam.clone().into()]);
    let simple = map.simplify_topology(2.0).unwrap();
    let expected = [line(&[[0.0, 0.0], [1.0, 1.0], [2.0, 0.0]]), beam];
    assert_eq!(
        simple,
        GeometryCollection(expected.map(Geometry::from).to_vec())
    );
}
