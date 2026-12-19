// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every query gives the same result as a linear search.
#![allow(clippy::expect_used, clippy::float_cmp, clippy::std_instead_of_core)] // Test code.

use geom_core::{Aabb, Point};
use geom_index::{KdTree, RTree, SpatialIndex, curve};
use proptest::collection::vec;
use proptest::prelude::*;
use std::collections::HashSet;

/// Coordinates on a small grid give many equal points and distances; the others give none.
fn coordinate() -> impl Strategy<Value = f64> {
    prop_oneof![(-5..=5).prop_map(f64::from), -6.0..6.0]
}

fn point<const N: usize>() -> impl Strategy<Value = Point<f64, N>> {
    prop::array::uniform::<_, N>(coordinate()).prop_map(Point::new)
}

fn aabb<const N: usize>() -> impl Strategy<Value = Aabb<f64, N>> {
    prop_oneof![
        (point(), point()).prop_map(|(a, b)| Aabb::from_corners(a, b)),
        (point::<N>(), prop::array::uniform::<_, N>(0.0..1.0)).prop_map(|(a, size)| {
            Aabb::from_corners(a, Point::new(core::array::from_fn(|i| a[i] + size[i])))
        }),
        point().prop_map(|p| Aabb::from_corners(p, p)),
    ]
}

/// Reference, independent of the one in the crate.
fn distance_squared<const N: usize>(b: &Aabb<f64, N>, p: Point<f64, N>) -> f64 {
    let nearest = Point::new(core::array::from_fn(|i| p[i].clamp(b.min()[i], b.max()[i])));
    p.distance_squared(nearest)
}

/// Compares an index to a linear search. Values are the positions in `items`.
fn check<I, const N: usize>(
    index: &I,
    items: &[(Aabb<f64, N>, usize)],
    value: impl Fn(&I::Item) -> usize,
    window: Aabb<f64, N>,
    center: Point<f64, N>,
    radius: f64,
    count: usize,
) -> Result<(), TestCaseError>
where
    I: SpatialIndex<f64, N>,
{
    let expected = |accept: &dyn Fn(&Aabb<f64, N>) -> bool| {
        let found = items.iter().filter(|(b, _)| accept(b));
        found.map(|(_, i)| *i).collect::<Vec<_>>()
    };
    let sorted = |found: Vec<usize>| {
        let mut found = found;
        found.sort_unstable();
        found
    };
    prop_assert_eq!(index.len(), items.len());
    prop_assert_eq!(
        sorted(index.iter().map(&value).collect()),
        expected(&|_| true)
    );
    prop_assert_eq!(
        sorted(index.query_aabb(window).map(&value).collect()),
        expected(&|b| b.intersects(&window))
    );
    prop_assert_eq!(
        sorted(index.within_radius(center, radius).map(&value).collect()),
        expected(&|b| distance_squared(b, center) <= radius * radius)
    );

    // Several items may be at the same distance: compare distances.
    let distance = |i: usize| {
        let (aabb, _) = items.iter().find(|(_, j)| *j == i).expect("known value");
        distance_squared(aabb, center)
    };
    let mut distances: Vec<f64> = items
        .iter()
        .map(|(b, _)| distance_squared(b, center))
        .collect();
    distances.sort_by(f64::total_cmp);
    let nearest = index.nearest(center).map(|item| distance(value(item)));
    prop_assert_eq!(nearest, distances.first().copied());
    let found: Vec<usize> = index
        .nearest_k(center, count)
        .iter()
        .map(|i| value(i))
        .collect();
    let unique: HashSet<_> = found.iter().collect();
    prop_assert_eq!(unique.len(), found.len());
    distances.truncate(count);
    prop_assert_eq!(
        found.into_iter().map(distance).collect::<Vec<_>>(),
        distances
    );
    Ok(())
}

fn numbered<X>(items: Vec<X>) -> Vec<(X, usize)> {
    items.into_iter().zip(0..).collect()
}

macro_rules! check_dimension {
    ($($name:ident $n:literal)*) => {$(
        proptest! {
            #[test]
            fn $name(
                boxes in vec(aabb::<$n>(), 0..400),
                points in vec(point::<$n>(), 0..400),
                removed in vec(any::<bool>(), 400),
                window in aabb(),
                center in point(),
                radius in 0.0..5.0,
                count in 0_usize..20,
            ) {
                let boxes = numbered(boxes);
                let loaded = RTree::bulk_load(boxes.clone());
                check(&loaded, &boxes, |i| i.1, window, center, radius, count)?;

                // The first half is loaded, the rest is added, then some are removed.
                let (first, rest) = boxes.split_at(boxes.len() / 2);
                let mut tree = RTree::bulk_load(first.to_vec());
                for (b, i) in rest {
                    tree.insert(*b, *i);
                }
                check(&tree, &boxes, |i| i.1, window, center, radius, count)?;
                let (gone, kept): (Vec<_>, Vec<_>) =
                    boxes.into_iter().partition(|(_, i)| removed[*i]);
                for (b, i) in &gone {
                    prop_assert_eq!(tree.remove(b, i), Some(*i));
                    prop_assert_eq!(tree.remove(b, i), None);
                }
                check(&tree, &kept, |i| i.1, window, center, radius, count)?;

                let points = numbered(points);
                let tree = KdTree::bulk_load(points.clone());
                let points: Vec<_> =
                    points.iter().map(|(p, i)| (Aabb::from_corners(*p, *p), *i)).collect();
                check(&tree, &points, |i| i.1, window, center, radius, count)?;
            }
        }
    )*};
}
check_dimension!(dimension_1 1 dimension_2 2 dimension_3 3 dimension_5 5);

proptest! {
    /// NaN items are never found, and do not hide the others.
    #[test]
    fn nan_hides_nothing(
        points in vec((point::<2>(), 0..6), 0..200),
        window in aabb(),
        center in point(),
    ) {
        let place = |(p, kind): &(Point<f64, 2>, i32)| match kind {
            0 => Point::new([f64::NAN, p[1]]),
            1 => Point::new([p[0], f64::NAN]),
            2 => Point::new([f64::NAN; 2]),
            _ => *p,
        };
        let points = numbered(points.iter().map(place).collect());
        let boxes: Vec<_> = points.iter().map(|(p, i)| (Aabb::from_corners(*p, *p), *i)).collect();
        let mut grown = RTree::new();
        for (b, i) in &boxes {
            grown.insert(*b, *i);
        }
        let real: Vec<_> = points.iter().filter(|(p, _)| p.is_finite()).collect();
        let mut inside: Vec<usize> = real
            .iter()
            .filter(|(p, _)| distance_squared(&window, *p) == 0.0)
            .map(|(_, i)| *i)
            .collect();
        inside.sort_unstable();
        let nearest = real.iter().map(|(p, _)| p.distance_squared(center)).min_by(f64::total_cmp);

        let kd = KdTree::bulk_load(points.clone());
        let mut results = vec![(
            kd.query_aabb(window).map(|i| i.1).collect::<Vec<_>>(),
            kd.nearest(center).map(|i| i.1),
            kd.nearest_k(center, 1000).len(),
        )];
        for tree in [RTree::bulk_load(boxes), grown] {
            results.push((
                tree.query_aabb(window).map(|i| i.1).collect(),
                tree.nearest(center).map(|i| i.1),
                tree.nearest_k(center, 1000).len(),
            ));
        }
        for (mut found, closest, count) in results {
            found.sort_unstable();
            prop_assert_eq!(&found, &inside);
            prop_assert_eq!(closest.map(|i| points[i].0.distance_squared(center)), nearest);
            prop_assert_eq!(count, real.len());
        }
    }

    /// The nearest circle, unlike the circle with the nearest box.
    #[test]
    fn nearest_by_uses_the_distance(
        circles in vec((point::<2>(), 0.0..2.0), 0..200),
        center in point::<2>(),
    ) {
        let gap = |(c, r): &(Point<f64, 2>, f64)| (c.distance(center) - r).max(0.0).powi(2);
        let tree = RTree::bulk_load(circles.iter().map(|(c, r)| {
            let corner = |r| Point::new([c[0] + r, c[1] + r]);
            (Aabb::from_corners(corner(-r), corner(*r)), (*c, *r))
        }).collect());
        let nearest = tree.nearest_by(center, |circle| Some(gap(circle))).map(|i| gap(&i.1));
        let expected = circles.iter().map(gap).min_by(f64::total_cmp);
        // The box of a circle is rounded.
        prop_assert!(nearest.is_some() == expected.is_some());
        if let (Some(a), Some(b)) = (nearest, expected) {
            prop_assert!((a - b).abs() < 1e-12);
        }
    }

    #[test]
    fn z_order_keeps_the_order_of_each_axis(a in any::<[u32; 2]>(), b in any::<[u32; 2]>()) {
        if a[0] <= b[0] && a[1] <= b[1] {
            prop_assert!(curve::z_order(a) <= curve::z_order(b));
        }
        let (x, y) = (curve::z_order([a[0], 0]), curve::z_order([0, a[1]]));
        prop_assert_eq!(curve::z_order(a), x | y);
        prop_assert_eq!(x & y, 0);
    }
}

/// On a Hilbert curve, successive cells share a side and each cell is visited once.
fn check_hilbert<const N: usize>(size: u32) {
    let count = size.pow(u32::try_from(N).expect("small"));
    let mut cells: Vec<[u32; N]> = (0..count)
        .map(|i| {
            core::array::from_fn(|axis| i / size.pow(u32::try_from(axis).expect("small")) % size)
        })
        .collect();
    cells.sort_by_key(|c| curve::hilbert(*c));
    // The curve fills the cube next to the origin first, so positions have no gaps.
    for (position, cell) in (0_u64..).zip(&cells) {
        assert_eq!(curve::hilbert(*cell), position);
    }
    for pair in cells.windows(2) {
        let steps: u32 = pair[0]
            .iter()
            .zip(&pair[1])
            .map(|(a, b)| a.abs_diff(*b))
            .sum();
        assert_eq!(steps, 1, "{pair:?}");
    }
}

#[test]
fn hilbert_visits_neighbors() {
    check_hilbert::<1>(64);
    check_hilbert::<2>(64);
    check_hilbert::<3>(16);
    check_hilbert::<4>(8);
}

#[test]
fn cells_of_a_grid() {
    let bounds = Aabb::from_corners(Point::new([-1.0, 0.0]), Point::new([1.0, 0.0]));
    let cell = |x: f64| curve::cell(Point::new([x, 0.0]), &bounds);
    assert_eq!(cell(-1.0), [0, 0]); // The box has no height.
    assert_eq!(cell(0.0), [1 << 31, 0]);
    assert_eq!(cell(1.0), [u32::MAX, 0]);
    assert_eq!(cell(-9.0), [0, 0]);
    assert_eq!(cell(9.0), [u32::MAX, 0]);
    assert_eq!(cell(f64::NAN), [0, 0]);
    let huge = Aabb::from_corners(Point::new([-f64::MAX; 3]), Point::new([f64::MAX; 3]));
    assert_eq!(curve::cell(Point::new([0.0; 3]), &huge), [1 << 20; 3]);
    assert_eq!(curve::cell(huge.max(), &huge), [(1 << 21) - 1; 3]);
    // Neither the largest size nor the smallest one is rounded.
    let least = f64::from_bits(1);
    let tiny = Aabb::from_corners(Point::new([0.0; 2]), Point::new([2.0 * least; 2]));
    assert_eq!(curve::cell(Point::new([least; 2]), &tiny), [1 << 31; 2]);
    assert_eq!(curve::z_order([u32::MAX >> 11; 3]), u64::MAX >> 1);
}

/// Squares of these distances are infinite, or zero.
#[test]
fn radius_without_a_square() {
    for unit in [1e200, 1e-200, f64::from_bits(1 << 20), 1.0] {
        // More than one bucket or node, in both directions.
        let items: Vec<_> = (0..100)
            .map(|i| {
                let x = f64::from(i) * unit;
                (Point::new(if i % 2 == 0 { [x, 0.0] } else { [0.0, -x] }), i)
            })
            .collect();
        let boxes = items
            .iter()
            .map(|(p, i)| (Aabb::from_corners(*p, *p), *i))
            .collect();
        let (kd, tree) = (KdTree::bulk_load(items), RTree::bulk_load(boxes));
        let origin = Point::origin();
        for (radius, count) in [(0.0, 1), (0.5, 1), (1.0, 2), (40.5, 41), (99.0, 100)] {
            let radius = radius * unit;
            assert_eq!(kd.within_radius(origin, radius).count(), count, "{radius}");
            assert_eq!(
                tree.within_radius(origin, radius).count(),
                count,
                "{radius}"
            );
        }
        // The distance, and not only each coordinate.
        let corner = Point::new([3.0 * unit, 4.0 * unit]);
        let kd = KdTree::bulk_load(vec![(corner, 0)]);
        assert_eq!(kd.within_radius(origin, 4.9 * unit).count(), 0);
        assert_eq!(kd.within_radius(origin, 5.1 * unit).count(), 1);
    }
}

#[test]
fn unusual_arguments() {
    let items: Vec<_> = (0..100)
        .map(|i| (Point::new([f64::from(i), 0.0]), i))
        .collect();
    let boxes = items
        .iter()
        .map(|(p, i)| (Aabb::from_corners(*p, *p), *i))
        .collect();
    let (kd, tree) = (KdTree::bulk_load(items), RTree::bulk_load(boxes));
    let origin = Point::origin();
    for (radius, count) in [(f64::INFINITY, 100), (0.0, 1), (-1.0, 0), (f64::NAN, 0)] {
        assert_eq!(kd.within_radius(origin, radius).count(), count);
        assert_eq!(tree.within_radius(origin, radius).count(), count);
    }
    let nan = Point::new([f64::NAN, 0.0]);
    assert!(kd.nearest(nan).is_none() && tree.nearest(nan).is_none());
    assert_eq!(kd.nearest_k(origin, usize::MAX).len(), 100);
    assert_eq!(tree.nearest_k(origin, usize::MAX).len(), 100);

    // Without any axis, all points are the same.
    let points = vec![(Point::<f64, 0>::new([]), 1); 100];
    let boxes = points
        .iter()
        .map(|(p, i)| (Aabb::from_corners(*p, *p), *i))
        .collect();
    let (kd, mut tree) = (KdTree::bulk_load(points), RTree::bulk_load(boxes));
    let p = Point::new([]);
    tree.insert(Aabb::from_corners(p, p), 2);
    assert_eq!(kd.within_radius(p, 0.0).count(), 100);
    assert_eq!(tree.within_radius(p, 0.0).count(), 101);
}
