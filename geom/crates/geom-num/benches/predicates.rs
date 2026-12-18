// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cost per call of the predicates: cargo bench -p geom-num
#![allow(missing_docs)] // criterion_group! generates an undocumented function.
#![allow(clippy::cast_possible_truncation, clippy::std_instead_of_core)]

use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use geom_num::{ExactPredicates, incircle, orient2d, orient3d};

const COUNT: usize = 1024;

/// Points spread over [0, 1]^N (additive recurrence): the filter settles every call.
fn spread<const N: usize>() -> Vec<[f64; N]> {
    const STEPS: [f64; 3] = [
        0.618_033_988_749_895,
        0.414_213_562_373_095,
        0.732_050_807_568_877,
    ];
    (0..COUNT + 3)
        .map(|i| core::array::from_fn(|axis| (f64::from(i as u32) * STEPS[axis]).fract()))
        .collect()
}

/// Nearly aligned points with rounded differences: the exact stages run.
fn nearly_aligned() -> Vec<[f64; 2]> {
    (0..COUNT + 3)
        .map(|i| {
            let t = f64::from(i as u32) * 0.1 + 0.3;
            [t, t * 1.1]
        })
        .collect()
}

fn benches(c: &mut Criterion) {
    let (p2, p3, aligned) = (spread::<2>(), spread::<3>(), nearly_aligned());
    let mut group = c.benchmark_group("predicates");
    group.throughput(Throughput::Elements(COUNT as u64));
    group.bench_function("orient2d", |b| {
        b.iter(|| {
            for p in black_box(&p2).windows(3).take(COUNT) {
                black_box(orient2d(p[0], p[1], p[2]));
            }
        });
    });
    group.bench_function("orient2d_unchecked", |b| {
        b.iter(|| {
            for p in black_box(&p2).windows(3).take(COUNT) {
                black_box(f64::orient2d_unchecked(p[0], p[1], p[2]));
            }
        });
    });
    group.bench_function("orient2d_nearly_aligned", |b| {
        b.iter(|| {
            for p in black_box(&aligned).windows(3).take(COUNT) {
                black_box(orient2d(p[0], p[1], p[2]));
            }
        });
    });
    group.bench_function("orient3d", |b| {
        b.iter(|| {
            for p in black_box(&p3).windows(4).take(COUNT) {
                black_box(orient3d(p[0], p[1], p[2], p[3]));
            }
        });
    });
    group.bench_function("incircle", |b| {
        b.iter(|| {
            for p in black_box(&p2).windows(4).take(COUNT) {
                black_box(incircle(p[0], p[1], p[2], p[3]));
            }
        });
    });
    group.bench_function("incircle_nearly_aligned", |b| {
        b.iter(|| {
            for p in black_box(&aligned).windows(4).take(COUNT) {
                black_box(incircle(p[0], p[1], p[2], p[3]));
            }
        });
    });
    group.finish();
}

criterion_group!(predicates, benches);
criterion_main!(predicates);
