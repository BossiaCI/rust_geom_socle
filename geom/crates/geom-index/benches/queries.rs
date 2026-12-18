// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cost of loading and querying, compared to `rstar`: cargo bench -p geom-index
//!
//! `GEOM_INDEX_POINTS` sets the sizes, 10 000 and 100 000 by default.
#![allow(missing_docs)] // criterion_group! generates an undocumented function.
#![allow(clippy::std_instead_of_core, clippy::unwrap_used)]
#![allow(clippy::cast_precision_loss)]

use std::hint::black_box;

use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use geom_core::{Aabb, Point};
use geom_index::{KdTree, RTree, SpatialIndex};
use rstar::primitives::GeomWithData;

/// Uniform points over the unit square, from a fixed generator (`SplitMix64`).
fn points(count: usize, mut state: u64) -> Vec<[f64; 2]> {
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    };
    (0..count).map(|_| [next(), next()]).collect()
}

fn sizes() -> Vec<usize> {
    let sizes = std::env::var("GEOM_INDEX_POINTS").unwrap_or_else(|_| "10000,100000".into());
    sizes.split(',').map(|s| s.parse().unwrap()).collect()
}

fn benches(c: &mut Criterion) {
    for size in sizes() {
        let points_list = points(size, 1);
        let boxes = || -> Vec<_> {
            let with_number = points_list.iter().zip(0_u32..);
            with_number
                .map(|(p, i)| (Aabb::from_corners(Point::new(*p), Point::new(*p)), i))
                .collect()
        };
        let places = || -> Vec<_> {
            let with_number = points_list.iter().zip(0_u32..);
            with_number.map(|(p, i)| (Point::new(*p), i)).collect()
        };
        let others = || -> Vec<_> {
            let with_number = points_list.iter().zip(0_u32..);
            with_number.map(|(p, i)| GeomWithData::new(*p, i)).collect()
        };

        let mut group = c.benchmark_group("load");
        group.sample_size(10);
        if size <= 100_000 {
            group.bench_function(BenchmarkId::new("r_tree", size), |b| {
                b.iter_batched(boxes, RTree::bulk_load, BatchSize::LargeInput);
            });
            group.bench_function(BenchmarkId::new("kd_tree", size), |b| {
                b.iter_batched(places, KdTree::bulk_load, BatchSize::LargeInput);
            });
            group.bench_function(BenchmarkId::new("rstar", size), |b| {
                b.iter_batched(others, rstar::RTree::bulk_load, BatchSize::LargeInput);
            });
            group.bench_function(BenchmarkId::new("r_tree_insert", size), |b| {
                b.iter_batched(
                    boxes,
                    |items| {
                        let mut tree = RTree::new();
                        for (aabb, i) in items {
                            tree.insert(aabb, i);
                        }
                        tree
                    },
                    BatchSize::LargeInput,
                );
            });
            group.bench_function(BenchmarkId::new("rstar_insert", size), |b| {
                b.iter_batched(
                    others,
                    |items| {
                        let mut tree = rstar::RTree::new();
                        for item in items {
                            tree.insert(item);
                        }
                        tree
                    },
                    BatchSize::LargeInput,
                );
            });
        }
        group.finish();

        let r_tree = RTree::bulk_load(boxes());
        let kd_tree = KdTree::bulk_load(places());
        let rstar = rstar::RTree::bulk_load(others());
        let queries = points(1 << 16, 2);

        let mut group = c.benchmark_group("window");
        // 10 points on average, whatever the size.
        let side = (10.0 / size as f64).sqrt();
        let window = |[x, y]: [f64; 2]| {
            Aabb::from_corners(Point::new([x, y]), Point::new([x + side, y + side]))
        };
        let mut query = queries.iter().copied().cycle();
        group.bench_function(BenchmarkId::new("r_tree", size), |b| {
            b.iter(|| {
                r_tree
                    .query_aabb(window(query.next().unwrap()))
                    .map(|i| i.1)
                    .max()
            });
        });
        group.bench_function(BenchmarkId::new("kd_tree", size), |b| {
            b.iter(|| {
                kd_tree
                    .query_aabb(window(query.next().unwrap()))
                    .map(|i| i.1)
                    .max()
            });
        });
        group.bench_function(BenchmarkId::new("rstar", size), |b| {
            b.iter(|| {
                let [x, y] = query.next().unwrap();
                let window = rstar::AABB::from_corners([x, y], [x + side, y + side]);
                rstar
                    .locate_in_envelope_intersecting(window)
                    .map(|i| i.data)
                    .max()
            });
        });
        group.finish();

        let mut group = c.benchmark_group("nearest");
        group.bench_function(BenchmarkId::new("r_tree", size), |b| {
            b.iter(|| black_box(r_tree.nearest(Point::new(query.next().unwrap()))));
        });
        group.bench_function(BenchmarkId::new("kd_tree", size), |b| {
            b.iter(|| black_box(kd_tree.nearest(Point::new(query.next().unwrap()))));
        });
        group.bench_function(BenchmarkId::new("rstar", size), |b| {
            b.iter(|| black_box(rstar.nearest_neighbor(query.next().unwrap())));
        });
        group.finish();
    }
}

criterion_group!(all, benches);
criterion_main!(all);
