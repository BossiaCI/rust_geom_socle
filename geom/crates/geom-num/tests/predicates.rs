// SPDX-License-Identifier: MIT OR Apache-2.0
//! Predicates against an exact computation on integers of arbitrary size.
//!
//! `GEOM_PREDICATE_CASES` sets the number of cases per predicate. The exit criterion of J1
//! is 10⁷, in release mode:
//!
//! GEOM_PREDICATE_CASES=10000000 cargo test --release -p geom-num --test predicates
#![allow(clippy::float_cmp)] // Exact values are the subject.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::expect_used,
    clippy::std_instead_of_core,
    clippy::unwrap_used
)] // Test code.

use std::cmp::Ordering;
use std::sync::atomic::{AtomicU64, Ordering as Atomic};

use geom_num::{
    CircleSide, ExactPredicates, Orientation, PlaneSide, Predicate, Real, incircle, orient2d,
    orient3d,
};
use num_bigint::BigInt;
use proptest::prelude::*;

// --- Exact reference ----------------------------------------------------------------------

/// x = mantissa × 2^exponent.
fn decompose(x: f64) -> (i64, u64) {
    let bits = x.to_bits();
    let biased = (bits >> 52) & 0x7ff;
    let fraction = i64::try_from(bits & ((1 << 52) - 1)).unwrap();
    let mantissa = if biased == 0 {
        fraction
    } else {
        fraction | (1 << 52)
    };
    (if x < 0.0 { -mantissa } else { mantissa }, biased.max(1))
}

/// The points as integers, all scaled by the same power of two: signs do not change.
fn exact<const N: usize, const P: usize>(points: [[f64; N]; P]) -> [[BigInt; N]; P] {
    let parts = points.map(|p| p.map(decompose));
    let exponents = parts.as_flattened().iter().filter(|(m, _)| *m != 0);
    let min = exponents.map(|(_, e)| *e).min().unwrap_or(0);
    parts.map(|p| p.map(|(m, e)| BigInt::from(m) << e.saturating_sub(min)))
}

fn sign(x: &BigInt) -> Ordering {
    x.cmp(&BigInt::ZERO)
}

fn sub<const N: usize>(p: &[BigInt; N], q: &[BigInt; N]) -> [BigInt; N] {
    std::array::from_fn(|i| &p[i] - &q[i])
}

fn minor<const N: usize>(p: &[BigInt; N], q: &[BigInt; N]) -> BigInt {
    &p[0] * &q[1] - &p[1] * &q[0]
}

fn exact_orient2d([a, b, c]: [[BigInt; 2]; 3]) -> Orientation {
    match sign(&minor(&sub(&a, &c), &sub(&b, &c))) {
        Ordering::Greater => Orientation::CounterClockwise,
        Ordering::Less => Orientation::Clockwise,
        Ordering::Equal => Orientation::Collinear,
    }
}

fn exact_orient3d([a, b, c, d]: [[BigInt; 3]; 4]) -> PlaneSide {
    let [a, b, c] = [sub(&a, &d), sub(&b, &d), sub(&c, &d)];
    let det = &a[2] * minor(&b, &c) + &b[2] * minor(&c, &a) + &c[2] * minor(&a, &b);
    match sign(&det) {
        Ordering::Greater => PlaneSide::Below,
        Ordering::Less => PlaneSide::Above,
        Ordering::Equal => PlaneSide::On,
    }
}

fn exact_incircle([a, b, c, d]: [[BigInt; 2]; 4]) -> CircleSide {
    let [a, b, c] = [sub(&a, &d), sub(&b, &d), sub(&c, &d)];
    let lift = |p: &[BigInt; 2]| &p[0] * &p[0] + &p[1] * &p[1];
    let det = lift(&a) * minor(&b, &c) + lift(&b) * minor(&c, &a) + lift(&c) * minor(&a, &b);
    match sign(&det) {
        Ordering::Greater => CircleSide::Inside,
        Ordering::Less => CircleSide::Outside,
        Ordering::Equal => CircleSide::On,
    }
}

// --- Generated cases ----------------------------------------------------------------------

/// SplitMix64: the same cases on every run.
struct Random(u64);

impl Random {
    fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.bits() % n
    }

    fn integer(&mut self, max: i32) -> f64 {
        f64::from(i32::try_from(self.below(2 * max as u64 + 1)).unwrap() - max)
    }

    /// In [-1, 1].
    fn unit(&mut self) -> f64 {
        (self.bits() >> 11) as f64 / (1_u64 << 52) as f64 - 1.0
    }

    /// Any exponent of the domain of the predicate, or zero.
    fn wide(&mut self, predicate: Predicate) -> f64 {
        if self.below(8) == 0 {
            return 0.0;
        }
        loop {
            let x = f64::from_bits(self.bits());
            if x.is_in_domain(predicate) {
                return x;
            }
        }
    }

    /// Moves a coordinate by at most 2 ulps. Zero stays: its neighbors are out of domain.
    fn nudge(&mut self, x: f64) -> f64 {
        match self.below(8) {
            _ if x == 0.0 => x,
            0 => x.next_up(),
            1 => x.next_down(),
            2 => x.next_up().next_up(),
            3 => x.next_down().next_down(),
            _ => x,
        }
    }

    fn points<const N: usize, const P: usize>(
        &mut self,
        mut f: impl FnMut(&mut Self) -> f64,
    ) -> [[f64; N]; P] {
        std::array::from_fn(|_| std::array::from_fn(|_| f(self)))
    }

    /// Cases common to all predicates; `degenerate` builds points on the line, plane or
    /// circle, up to rounding.
    fn case<const N: usize, const P: usize>(
        &mut self,
        predicate: Predicate,
        degenerate: impl Fn(&mut Self) -> [[f64; N]; P],
    ) -> [[f64; N]; P] {
        let points = match self.below(8) {
            0 => self.points(Self::unit),
            1 => self.points(|r| r.wide(predicate)),
            2 => self.points(|r| r.integer(3)),
            3 => {
                // Close points far from the origin, as in projected coordinates.
                let origin: [[f64; N]; 1] = self.points(|r| r.unit() * 1e7);
                let offsets: [[f64; N]; P] = self.points(|r| r.unit() * 1e-3);
                offsets.map(|p| std::array::from_fn(|i| origin[0][i] + p[i]))
            }
            4 | 5 => degenerate(self),
            _ => degenerate(self).map(|p| p.map(|x| self.nudge(x))),
        };
        // Degenerate constructions and nudges can land on a subnormal number.
        points.map(|p| p.map(|x| if x.is_in_domain(predicate) { x } else { 0.0 }))
    }

    fn near_line(&mut self) -> [[f64; 2]; 3] {
        let scale = [1.0, 1e-9, 1e6][self.below(3) as usize];
        let [a, b]: [[f64; 2]; 2] = self.points(|r| r.unit() * scale);
        let t = self.unit() * 2.0;
        [a, b, [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]]
    }

    fn near_plane(&mut self) -> [[f64; 3]; 4] {
        let scale = [1.0, 1e-9, 1e6][self.below(3) as usize];
        let exact = self.below(2) == 0;
        let pick = |r: &mut Self, max| {
            if exact {
                r.integer(max)
            } else {
                r.unit() * scale
            }
        };
        let [a, b, c]: [[f64; 3]; 3] = self.points(|r| pick(r, 1000));
        let (s, t) = (pick(self, 3), pick(self, 3));
        let d = |i| a[i] + s * (b[i] - a[i]) + t * (c[i] - a[i]);
        [a, b, c, [d(0), d(1), d(2)]]
    }

    /// Integer points exactly on a circle of radius 65, moved and scaled, or rounded points.
    fn near_circle(&mut self) -> [[f64; 2]; 4] {
        const ARC: [[f64; 2]; 7] = [
            [65.0, 0.0],
            [63.0, 16.0],
            [60.0, 25.0],
            [56.0, 33.0],
            [52.0, 39.0],
            [0.0, 65.0],
            [39.0, 52.0],
        ];
        let center = [self.unit() * 100.0, self.unit() * 100.0];
        let exact = self.below(2) == 0;
        let scale = f64::powi(2.0, i32::try_from(self.below(40)).unwrap() - 20);
        std::array::from_fn(|_| {
            if exact {
                let [x, y] = ARC[self.below(7) as usize];
                let flip = self.below(4);
                let x = if flip & 1 == 0 { x } else { -x };
                let y = if flip & 2 == 0 { y } else { -y };
                [x * scale, y * scale]
            } else {
                let (s, c) = (self.unit() * 4.0).sin_cos();
                [center[0] + 65.0 * c, center[1] + 65.0 * s]
            }
        })
    }
}

/// Runs the cases on several threads. `check` returns whether the case was degenerate.
fn run_cases(check: impl Fn(&mut Random) -> bool + Sync) {
    let cases: u64 = std::env::var("GEOM_PREDICATE_CASES")
        .map_or(20_000, |v| v.parse().expect("a number of cases"));
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8)) as u64;
    let degenerate = AtomicU64::new(0);
    std::thread::scope(|scope| {
        for thread in 0..threads {
            let (check, degenerate) = (&check, &degenerate);
            scope.spawn(move || {
                let mut random = Random(thread << 32);
                let count = (0..cases.div_ceil(threads))
                    .filter(|_| check(&mut random))
                    .count();
                degenerate.fetch_add(count as u64, Atomic::Relaxed);
            });
        }
    });
    // Guards against a generator that would only produce easy cases.
    let degenerate = degenerate.into_inner();
    assert!(
        degenerate > cases / 100,
        "only {degenerate} degenerate cases"
    );
}

#[test]
fn orient2d_is_exact() {
    run_cases(|random| {
        let p = random.case(Predicate::Orient2d, Random::near_line);
        let expected = exact_orient2d(exact(p));
        assert_eq!(orient2d(p[0], p[1], p[2]), Some(expected), "{p:?}");
        expected == Orientation::Collinear
    });
}

#[test]
fn line_crossing_is_accurate_even_if_nearly_parallel() {
    run_cases(|random| {
        // Both segments are nearly on one line, around its middle.
        let [a, b] = [(); 2].map(|()| [random.unit(), random.unit()]);
        let mut near = |t: f64| {
            [0, 1].map(|i| {
                let x = a[i] + (b[i] - a[i]) * t;
                let x = random.nudge(x);
                random.nudge(x)
            })
        };
        let (c, d) = (near(0.3), near(0.9));
        let p = f64::line_crossing(a, b, c, d);
        let size = [a, b]
            .as_flattened()
            .iter()
            .fold(0.0, |m: f64, x| m.max(x.abs()));
        let [a, b, c, d, p, error] = exact([a, b, c, d, p, [4.0 * f64::EPSILON * size, 0.0]]);
        let side = |p: &[BigInt; 2]| minor(&sub(&c, p), &sub(&d, p));
        let (from_a, from_b) = (side(&a), side(&b));
        if sign(&from_a) != sign(&from_b).reverse() || sign(&from_a).is_eq() {
            return false;
        }
        // Exact crossing: a + (b - a) from_a / total.
        let total = &from_a - &from_b;
        for i in 0..2 {
            let difference = (&p[i] - &a[i]) * &total - (&b[i] - &a[i]) * &from_a;
            assert!(difference.magnitude() <= (&error[0] * &total).magnitude());
        }
        true
    });
}

#[test]
fn circle_center_is_accurate_even_if_nearly_flat() {
    run_cases(|random| {
        let [a, b] = [(); 2].map(|()| [random.unit(), random.unit()]);
        let t = random.unit();
        let c = [0, 1].map(|i| {
            let x = a[i] + (b[i] - a[i]) * t;
            random.nudge(x)
        });
        let p = f64::circle_center(a, b, c);
        let size = [a, p]
            .as_flattened()
            .iter()
            .fold(0.0, |m: f64, x| m.max(x.abs()));
        let [ea, eb, ec, ep, error] = exact([a, b, c, p, [8.0 * f64::EPSILON * size, 0.0]]);
        let (u, v) = (sub(&eb, &ea), sub(&ec, &ea));
        let twice_area: BigInt = minor(&u, &v) * 2;
        if sign(&twice_area).is_eq() {
            return false;
        }
        let square = |w: &[BigInt; 2]| &w[0] * &w[0] + &w[1] * &w[1];
        let offset = |i: usize| square(&u) * &v[i] - square(&v) * &u[i];
        for (i, expected) in [offset(1), -offset(0)].into_iter().enumerate() {
            let difference = (&ep[i] - &ea[i]) * &twice_area - expected;
            assert!(difference.magnitude() <= (&error[0] * &twice_area).magnitude());
        }
        true
    });
}

#[test]
fn comparison_of_distances_is_exact() {
    run_cases(|random| {
        let [p, a] = [(); 2].map(|()| [random.unit(), random.unit()]);
        // Another point on the same circle, up to rounding: a turn, or a symmetry.
        let [x, y] = [a[0] - p[0], a[1] - p[1]];
        let b = if random.unit() > 0.5 {
            [p[0] + 0.6 * x - 0.8 * y, p[1] + 0.8 * x + 0.6 * y]
        } else {
            [p[0] - y, p[1] + x]
        };
        let b = b.map(|x| random.nudge(x));
        let [ep, ea, eb] = exact([p, a, b]);
        let square = |q: &[BigInt; 2]| {
            let w = sub(q, &ep);
            &w[0] * &w[0] + &w[1] * &w[1]
        };
        let expected = square(&ea).cmp(&square(&eb));
        assert_eq!(
            f64::compare_distances(p, a, b),
            expected,
            "{p:?} {a:?} {b:?}"
        );
        assert_eq!(f64::compare_distances(p, b, a), expected.reverse());
        true
    });
    // At the limit of the domain, and beyond what f32 can subtract.
    let m = 2_f64.powi(510);
    assert_eq!(
        f64::compare_distances([-m, -m], [m, m], [m, m.next_down()]),
        Ordering::Greater
    );
    let far = f32::MAX;
    assert_eq!(
        f32::compare_distances([-far, 0.0], [far, 0.0], [0.0, 0.0]),
        Ordering::Greater
    );
    assert_eq!(
        f32::circle_center([-far, 0.0], [far, 0.0], [0.0, far]),
        [0.0, 0.0]
    );
}

#[test]
fn orient3d_is_exact() {
    run_cases(|random| {
        let p = random.case(Predicate::Orient3d, Random::near_plane);
        let expected = exact_orient3d(exact(p));
        assert_eq!(orient3d(p[0], p[1], p[2], p[3]), Some(expected), "{p:?}");
        expected == PlaneSide::On
    });
}

#[test]
fn incircle_is_exact() {
    run_cases(|random| {
        let p = random.case(Predicate::Incircle, Random::near_circle);
        let expected = exact_incircle(exact(p));
        assert_eq!(incircle(p[0], p[1], p[2], p[3]), Some(expected), "{p:?}");
        expected == CircleSide::On
    });
}

/// Shewchuk's figure: a point moved by 256 × 256 steps of one ulp near a line.
#[test]
fn shewchuk_grid() {
    let (b, c) = ([12.0, 12.0], [24.0, 24.0]);
    let step = f64::EPSILON / 2.0; // One ulp of 0.5.
    for i in 0..256 {
        for j in 0..256 {
            let a = [0.5 + f64::from(i) * step, 0.5 + f64::from(j) * step];
            let expected = match i.cmp(&j) {
                Ordering::Greater => Orientation::Clockwise,
                Ordering::Less => Orientation::CounterClockwise,
                Ordering::Equal => Orientation::Collinear,
            };
            assert_eq!(exact_orient2d(exact([a, b, c])), expected);
            assert_eq!(orient2d(a, b, c), Some(expected));
        }
    }
}

/// Second opinion: the `robust` crate, a port of Shewchuk's C code.
#[test]
fn agrees_with_the_robust_crate() {
    fn same(ours: bool, reversed: bool, theirs: f64) {
        assert_eq!((ours, reversed), (theirs > 0.0, theirs < 0.0));
    }
    let mut random = Random(1);
    for _ in 0..20_000 {
        let p = random.near_line().map(|p| p.map(|x| random.nudge(x)));
        let [a, b, c] = p.map(|[x, y]| robust::Coord { x, y });
        let side = orient2d(p[0], p[1], p[2]).unwrap();
        let (ccw, cw) = (Orientation::CounterClockwise, Orientation::Clockwise);
        same(side == ccw, side == cw, robust::orient2d(a, b, c));

        let p = random.near_plane().map(|p| p.map(|x| random.nudge(x)));
        let [a, b, c, d] = p.map(|[x, y, z]| robust::Coord3D { x, y, z });
        let side = orient3d(p[0], p[1], p[2], p[3]).unwrap();
        let (below, above) = (PlaneSide::Below, PlaneSide::Above);
        same(side == below, side == above, robust::orient3d(a, b, c, d));

        let p = random.near_circle().map(|p| p.map(|x| random.nudge(x)));
        let [a, b, c, d] = p.map(|[x, y]| robust::Coord { x, y });
        let side = incircle(p[0], p[1], p[2], p[3]).unwrap();
        let (inside, outside) = (CircleSide::Inside, CircleSide::Outside);
        same(
            side == inside,
            side == outside,
            robust::incircle(a, b, c, d),
        );
    }
}

// --- Input domain -------------------------------------------------------------------------

/// Extreme magnitudes of the domain, with full mantissas: no overflow nor underflow.
#[test]
fn exact_at_the_limits_of_the_domain() {
    fn values(min: i32, max: i32) -> Vec<f64> {
        let (min, max) = (f64::powi(2.0, min), f64::powi(2.0, max));
        let positive = [
            min,
            min.next_up(),
            min * 1.1,
            max,
            max.next_down(),
            max / 1.1,
        ];
        positive
            .into_iter()
            .flat_map(|x| [x, -x])
            .chain([0.0])
            .collect()
    }
    let mut random = Random(2);
    for (predicate, min, max) in [
        (Predicate::Orient2d, -485, 510),
        (Predicate::Orient3d, -306, 339),
        (Predicate::Incircle, -216, 253),
    ] {
        let values = values(min, max);
        for x in &values {
            assert!(x.is_in_domain(predicate));
        }
        let (min, max) = (f64::powi(2.0, min), f64::powi(2.0, max));
        for bad in [
            min.next_down(),
            max.next_up(),
            f64::NAN,
            f64::INFINITY,
            f64::from_bits(1),
        ] {
            assert!(!bad.is_in_domain(predicate) && !(-bad).is_in_domain(predicate));
        }
        // Only small values, only large ones, or both.
        let small: Vec<f64> = values.iter().copied().filter(|x| x.abs() < 1.0).collect();
        let large: Vec<f64> = values
            .iter()
            .copied()
            .filter(|x| !(0.0 < x.abs() && x.abs() < 1.0))
            .collect();
        for set in [&values, &small, &large] {
            for _ in 0..10_000 {
                let mut pick = |r: &mut Random| set[r.below(set.len() as u64) as usize];
                match predicate {
                    Predicate::Orient2d => {
                        let p: [[f64; 2]; 3] = random.points(&mut pick);
                        assert_eq!(
                            orient2d(p[0], p[1], p[2]),
                            Some(exact_orient2d(exact(p))),
                            "{p:?}"
                        );
                    }
                    Predicate::Orient3d => {
                        let p: [[f64; 3]; 4] = random.points(&mut pick);
                        assert_eq!(
                            orient3d(p[0], p[1], p[2], p[3]),
                            Some(exact_orient3d(exact(p))),
                            "{p:?}"
                        );
                    }
                    _ => {
                        let p: [[f64; 2]; 4] = random.points(&mut pick);
                        assert_eq!(
                            incircle(p[0], p[1], p[2], p[3]),
                            Some(exact_incircle(exact(p))),
                            "{p:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn reversed_points_give_the_reversed_orientation() {
    for c in [[0, 1], [0, -1], [5, 0]] {
        let (a, b) = ([0, 0], [2, 0]);
        let turn = orient2d(a, b, c).unwrap();
        assert_eq!(orient2d(c, b, a), Some(turn.reversed()));
    }
}

#[test]
fn equal_points_define_no_circle() {
    let (a, c) = ([0, 0], [1, 0]);
    for d in [[0, 1], [0, -1], [9, 9]] {
        assert_eq!(incircle(a, a, c, d), Some(CircleSide::On));
    }
    // Distinct collinear points: only the points of their line are `On`.
    assert_eq!(incircle(a, c, [2, 0], [7, 0]), Some(CircleSide::On));
    assert_ne!(incircle(a, c, [2, 0], [0, 1]), Some(CircleSide::On));
}

#[test]
fn no_answer_outside_the_domain() {
    for bad in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::MAX,
        f64::MIN_POSITIVE,
        f64::from_bits(1),
    ] {
        for position in 0..12 {
            let mut p = [
                [1.0, 2.0, 4.0],
                [3.0, 5.0, 1.0],
                [7.0, 1.0, 2.0],
                [2.0, 2.0, 9.0],
            ];
            p[position / 3][position % 3] = bad;
            assert_eq!(orient3d(p[0], p[1], p[2], p[3]), None);
            let q = p.map(|p| [p[0], p[1]]);
            if position % 3 < 2 {
                assert_eq!(incircle(q[0], q[1], q[2], q[3]), None);
                if position < 9 {
                    assert_eq!(orient2d(q[0], q[1], q[2]), None);
                }
            }
        }
    }
    assert_eq!(orient2d([f32::NAN, 0.0], [1.0, 0.0], [0.0, 1.0]), None);
    let max = 1_i64 << 62;
    assert_eq!(orient2d([max + 1, 0], [1, 0], [0, 1]), None);
    assert_eq!(orient2d([i64::MIN, 0], [1, 0], [0, 1]), None);
    assert_eq!(
        incircle([(1_i64 << 53) + 1, 0], [1, 0], [0, 1], [0, 0]),
        None
    );
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "all_in_domain")]
fn unchecked_predicates_check_in_debug_builds() {
    let _ = f64::orient2d_unchecked([f64::NAN, 0.0], [1.0, 0.0], [0.0, 1.0]);
}

// --- Other number types -------------------------------------------------------------------

#[test]
fn f32_is_exact_for_all_finite_values() {
    let mut random = Random(3);
    let extremes = [
        f32::MAX,
        f32::MIN,
        f32::from_bits(1),
        -f32::from_bits(1),
        f32::MIN_POSITIVE,
        0.0,
        1.0,
    ];
    for round in 0..20_000 {
        let mut pick = |r: &mut Random| {
            if round % 2 == 0 {
                return f64::from(extremes[r.below(7) as usize]);
            }
            let x = f32::from_bits(r.bits() as u32);
            f64::from(if x.is_finite() { x } else { 0.0 })
        };
        let narrow = |x: f64| x as f32;
        let p: [[f64; 3]; 4] = random.points(&mut pick);
        let [a, b, c, d] = p.map(|p| p.map(narrow));
        assert_eq!(
            orient3d(a, b, c, d),
            Some(exact_orient3d(exact(p))),
            "{p:?}"
        );
        let q = p.map(|p| [p[0], p[1]]);
        let [a, b, c, d] = q.map(|p| p.map(narrow));
        assert_eq!(
            incircle(a, b, c, d),
            Some(exact_incircle(exact(q))),
            "{q:?}"
        );
        assert_eq!(
            orient2d(a, b, c),
            Some(exact_orient2d(exact([q[0], q[1], q[2]]))),
            "{q:?}"
        );
    }
}

#[test]
fn integers_are_exact_in_their_whole_domain() {
    fn big<const N: usize, const P: usize>(p: [[i64; N]; P]) -> [[BigInt; N]; P] {
        p.map(|p| p.map(BigInt::from))
    }
    let mut random = Random(4);
    for round in 0..20_000 {
        // Corners of the domain and their neighbors, small values, or any value.
        let mut points = |max: i64| -> [[i64; 3]; 4] {
            std::array::from_fn(|_| {
                std::array::from_fn(|_| match round % 3 {
                    0 => [max, -max, max - 1, 1 - max, 0, 1][random.below(6) as usize],
                    1 => random.below(9) as i64 - 4,
                    _ => (random.bits() as i64) % (max + 1),
                })
            })
        };
        let p = points(1 << 53);
        assert_eq!(
            orient3d(p[0], p[1], p[2], p[3]),
            Some(exact_orient3d(big(p))),
            "{p:?}"
        );
        let q = p.map(|p| [p[0], p[1]]);
        assert_eq!(
            incircle(q[0], q[1], q[2], q[3]),
            Some(exact_incircle(big(q))),
            "{q:?}"
        );
        let q = points(1 << 62).map(|p| [p[0], p[1]]);
        let expected = exact_orient2d(big([q[0], q[1], q[2]]));
        assert_eq!(orient2d(q[0], q[1], q[2]), Some(expected), "{q:?}");

        let p = points(i64::from(i32::MAX)).map(|p| {
            p.map(|x| {
                if x < 1 - i64::from(i32::MAX) {
                    i64::from(i32::MIN)
                } else {
                    x
                }
            })
        });
        let [a, b, c, d] = p.map(|p| p.map(|x| i32::try_from(x).unwrap()));
        assert_eq!(orient3d(a, b, c, d), Some(exact_orient3d(big(p))), "{p:?}");
        let q = p.map(|p| [p[0], p[1]]);
        let [a, b, c, d] = q.map(|p| p.map(|x| i32::try_from(x).unwrap()));
        assert_eq!(incircle(a, b, c, d), Some(exact_incircle(big(q))), "{q:?}");
        assert_eq!(
            orient2d(a, b, c),
            Some(exact_orient2d(big([q[0], q[1], q[2]]))),
            "{q:?}"
        );
    }
}

// --- Properties ---------------------------------------------------------------------------

fn coordinate() -> impl Strategy<Value = f64> {
    prop_oneof![-1e6..1e6, (-20_i32..20).prop_map(f64::from), -1e-6..1e-6]
        .prop_filter("domain", |x: &f64| x.is_in_domain(Predicate::Incircle))
}

fn point() -> impl Strategy<Value = [f64; 2]> {
    [coordinate(), coordinate()]
}

proptest! {
    #[test]
    fn orient2d_is_antisymmetric_and_cyclic(a in point(), b in point(), c in point()) {
        let turn = orient2d(a, b, c);
        prop_assert_eq!(orient2d(b, a, c), turn.map(Orientation::reversed));
        prop_assert_eq!(orient2d(b, c, a), turn);
    }

    #[test]
    fn integer_translations_change_nothing(
        p in [[-1000_i64..1000, -1000..1000], [-1000..1000, -1000..1000], [-1000..1000, -1000..1000]],
        t in [-1_000_000_000_i64..1_000_000_000, -1_000_000_000..1_000_000_000],
    ) {
        let moved = p.map(|p| [p[0] + t[0], p[1] + t[1]]);
        let turn = orient2d(p[0], p[1], p[2]);
        prop_assert_eq!(orient2d(moved[0], moved[1], moved[2]), turn);
        // The integer and floating-point predicates agree.
        let [a, b, c] = moved.map(|p| p.map(|x| x as f64));
        prop_assert_eq!(orient2d(a, b, c), turn);
    }

    #[test]
    fn incircle_is_cyclic_and_changes_side_with_orientation(
        a in point(), b in point(), c in point(), d in point(),
    ) {
        let side = incircle(a, b, c, d);
        prop_assert_eq!(incircle(b, c, a, d), side);
        let swapped = match side {
            Some(CircleSide::Inside) => Some(CircleSide::Outside),
            Some(CircleSide::Outside) => Some(CircleSide::Inside),
            other => other,
        };
        prop_assert_eq!(incircle(b, a, c, d), swapped);
    }
}

#[test]
fn line_crossing_of_extreme_lines() {
    // Far from both segments: the distances of `a` and `b` are the same once rounded.
    let d = [2.0, 1.0 + f64::EPSILON];
    let p = f64::line_crossing([0.0, 0.0], [1.0, 0.0], [0.0, 1.0], d);
    assert_eq!(p, [-(2.0_f64.powi(53)), 0.0]);
    // Determinants as small as numbers can be.
    let (l, u) = (2.0_f64.powi(-485), 2.0_f64.powi(-537));
    let n = 2.0_f64.powi(50);
    let b = [l + n * u, l + (n - 1.0) * u];
    let [x, y] = f64::line_crossing([l, l], b, [l + u, l + u], [b[0] - u, b[1] - u]);
    let middle = l + n / 2.0 * u;
    assert!((x - middle).abs() <= 2.0 * u && (y - middle).abs() <= 2.0 * u);
    // And as large.
    let m = 2.0_f64.powi(510);
    let p = f64::line_crossing([-m, -m], [m, m], [-m, m], [m, -m]);
    assert_eq!(p, [0.0, 0.0]);
}
