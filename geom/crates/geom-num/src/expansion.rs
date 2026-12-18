// SPDX-License-Identifier: MIT OR Apache-2.0
//! Exact arithmetic on `f64` expansions.
//!
//! An expansion represents a number exactly, as a sum of `f64` whose bits do not overlap,
//! sorted by increasing magnitude. Its sign is the sign of its last term.
//!
//! Reference: J. R. Shewchuk, *Adaptive Precision Floating-Point Arithmetic and Fast Robust
//! Geometric Predicates*, Discrete & Computational Geometry 18, 1997. Theorem numbers below
//! refer to this paper.
//!
//! Everything here is exact as long as nothing overflows and no product underflows: the
//! predicates guarantee it through their input domain.

use core::cmp::Ordering;

/// `(x, y)` with x = fl(a + b) and x + y = a + b exactly, if |a| ≥ |b| (theorem 6).
#[inline]
fn fast_two_sum(a: f64, b: f64) -> (f64, f64) {
    let x = a + b;
    (x, b - (x - a))
}

/// `(x, y)` with x = fl(a + b) and x + y = a + b exactly (Knuth, theorem 7).
#[inline]
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let x = a + b;
    let b_virtual = x - a;
    let a_virtual = x - b_virtual;
    (x, (a - a_virtual) + (b - b_virtual))
}

/// `(x, y)` with x = fl(a × b) and x + y = a × b exactly.
#[inline]
fn two_product(a: f64, b: f64) -> (f64, f64) {
    // `mul_add` is only fast, and only available without `libm`, with an FMA instruction.
    #[cfg(all(feature = "std", any(target_arch = "aarch64", target_feature = "fma")))]
    {
        let x = a * b;
        (x, a.mul_add(b, -x))
    }
    #[cfg(not(all(feature = "std", any(target_arch = "aarch64", target_feature = "fma"))))]
    two_product_split(a, b)
}

/// [`two_product`] without FMA (Dekker and Veltkamp, theorem 18).
#[cfg(any(
    test,
    not(all(feature = "std", any(target_arch = "aarch64", target_feature = "fma")))
))]
#[inline]
fn two_product_split(a: f64, b: f64) -> (f64, f64) {
    /// Splits a number in two halves of at most 26 bits (theorem 17).
    #[inline]
    fn split(a: f64) -> (f64, f64) {
        const SPLITTER: f64 = 134_217_729.0; // 2²⁷ + 1
        let c = SPLITTER * a;
        let high = c - (c - a);
        (high, a - high)
    }
    let x = a * b;
    let (a_high, a_low) = split(a);
    let (b_high, b_low) = split(b);
    let error = x - a_high * b_high - a_low * b_high - a_high * b_low;
    (x, a_low * b_low - error)
}

/// Expansion of at most `N` terms, on the stack. Zero terms are never stored, so simple
/// inputs (integers, short decimals in binary) keep the computations short.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Expansion<const N: usize> {
    terms: [f64; N],
    len: usize,
}

impl<const N: usize> Expansion<N> {
    const ZERO: Self = Self {
        terms: [0.0; N],
        len: 0,
    };

    #[inline]
    fn push(&mut self, term: f64) {
        if term != 0.0 {
            self.terms[self.len] = term;
            self.len += 1;
        }
    }

    #[inline]
    fn terms(&self) -> &[f64] {
        &self.terms[..self.len]
    }

    /// Sign of the exact value.
    pub(crate) fn sign(&self) -> Ordering {
        self.terms().last().map_or(Ordering::Equal, |term| {
            if *term > 0.0 {
                Ordering::Greater
            } else {
                Ordering::Less
            }
        })
    }

    /// Approximate value, within one ulp.
    pub(crate) fn estimate(&self) -> f64 {
        self.terms().iter().sum()
    }

    /// Exact product by one number (SCALE-EXPANSION, theorem 19). Requires R ≥ 2N.
    fn scale<const R: usize>(&self, factor: f64) -> Expansion<R> {
        const { assert!(R >= 2 * N) };
        let mut result = Expansion::ZERO;
        let Some((first, rest)) = self.terms().split_first() else {
            return result;
        };
        let (mut q, low) = two_product(*first, factor);
        result.push(low);
        for term in rest {
            let (high, low) = two_product(*term, factor);
            let (sum, error) = two_sum(q, low);
            result.push(error);
            let (next, error) = fast_two_sum(high, sum);
            result.push(error);
            q = next;
        }
        result.push(q);
        result
    }

    /// Exact sum (FAST-EXPANSION-SUM, theorem 13). The result must fit in `R` terms.
    fn merge<const M: usize, const R: usize>(&self, other: &Expansion<M>) -> Expansion<R> {
        let mut result = Expansion::ZERO;
        let (mut left, mut right) = (self.terms(), other.terms());
        // Takes the terms of both expansions by increasing magnitude.
        let mut next = || {
            let from_left = match (left.first(), right.first()) {
                (Some(a), Some(b)) => a.abs() < b.abs(),
                (a, _) => a.is_some(),
            };
            let source = if from_left { &mut left } else { &mut right };
            let (term, rest) = source.split_first()?;
            *source = rest;
            Some(*term)
        };
        let Some(mut q) = next() else {
            return result;
        };
        while let Some(term) = next() {
            // The paper uses FAST-TWO-SUM for the first step: same result, TWO-SUM is safe.
            let (sum, error) = two_sum(q, term);
            result.push(error);
            q = sum;
        }
        result.push(q);
        result
    }

    /// Exact sum. Requires R ≥ N + M.
    pub(crate) fn add<const M: usize, const R: usize>(&self, other: &Expansion<M>) -> Expansion<R> {
        const { assert!(R >= N + M) };
        self.merge(other)
    }

    /// Exact difference. Requires R ≥ N + M.
    pub(crate) fn sub<const M: usize, const R: usize>(&self, other: &Expansion<M>) -> Expansion<R> {
        let mut opposite = *other;
        for term in &mut opposite.terms[..other.len] {
            *term = -*term;
        }
        self.add(&opposite)
    }

    /// Exact product by a difference. Requires R ≥ 4N.
    pub(crate) fn mul<const R: usize>(&self, other: &Difference) -> Expansion<R> {
        const { assert!(R >= 4 * N) };
        // Each of the two products has at most 2N terms.
        let low: Expansion<R> = self.scale(other.tail);
        low.merge(&self.scale::<R>(other.head))
    }
}

/// Exact difference of two numbers: `head` is the rounded difference, `tail` its error.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Difference {
    pub(crate) head: f64,
    pub(crate) tail: f64,
}

impl Difference {
    #[inline]
    pub(crate) fn new(a: f64, b: f64) -> Self {
        let (head, tail) = two_sum(a, -b);
        Self { head, tail }
    }

    #[inline]
    pub(crate) fn is_rounded(&self) -> bool {
        self.tail != 0.0
    }

    /// The same difference, without its error.
    #[inline]
    pub(crate) fn rounded(self) -> Self {
        Self {
            head: self.head,
            tail: 0.0,
        }
    }

    pub(crate) fn expansion(&self) -> Expansion<2> {
        let mut result = Expansion::ZERO;
        result.push(self.tail);
        result.push(self.head);
        result
    }
}

#[cfg(test)]
mod tests {
    extern crate alloc;
    use alloc::vec::Vec;

    use num_bigint::BigInt;

    use super::*;

    /// Exact value × 2¹⁰⁷⁴.
    fn exact(x: f64) -> BigInt {
        let bits = x.to_bits();
        let exponent = (bits >> 52) & 0x7ff;
        let fraction = bits & ((1 << 52) - 1);
        let mantissa = if exponent == 0 {
            fraction
        } else {
            fraction | (1 << 52)
        };
        let magnitude = BigInt::from(mantissa) << exponent.saturating_sub(1);
        if x < 0.0 { -magnitude } else { magnitude }
    }

    fn value<const N: usize>(e: &Expansion<N>) -> BigInt {
        e.terms().iter().map(|t| exact(*t)).sum()
    }

    /// Pseudo-random numbers with exponents in [-60, 60] (SplitMix64).
    fn numbers(count: usize) -> Vec<f64> {
        let mut state = 7_u64;
        let mut next = || {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let z = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        };
        (0..count)
            .map(|_| {
                let exponent = 1023 - 60 + next() % 121;
                f64::from_bits((next() & !(0x7ff << 52)) | (exponent << 52))
            })
            .collect()
    }

    #[test]
    fn two_products_are_exact() {
        for &[a, b] in numbers(4000).as_chunks().0 {
            let expected = exact(a) * exact(b);
            for (x, y) in [two_product(a, b), two_product_split(a, b)] {
                assert_eq!((exact(x) + exact(y)) << 1074, expected);
                assert_eq!(x.to_bits(), (a * b).to_bits());
            }
        }
    }

    #[test]
    fn operations_are_exact_and_keep_terms_sorted() {
        fn check<const N: usize>(e: &Expansion<N>) {
            assert!(e.terms().windows(2).all(|w| w[0].abs() < w[1].abs()));
            assert_eq!(e.sign(), value(e).sign().cmp(&num_bigint::Sign::NoSign));
        }
        for v in numbers(16_000).as_chunks::<8>().0 {
            let [a, b, c, d] = core::array::from_fn(|i| Difference::new(v[2 * i], v[2 * i + 1]));
            assert_eq!(value(&a.expansion()), exact(v[0]) - exact(v[1]));
            let ab: Expansion<8> = a.expansion().mul(&b);
            let cd: Expansion<8> = c.expansion().mul(&d);
            let ab_value = value(&a.expansion()) * value(&b.expansion());
            assert_eq!(value(&ab) << 1074, ab_value);
            let difference: Expansion<16> = ab.sub(&cd);
            let sum: Expansion<16> = ab.add(&cd);
            assert_eq!(value(&difference), value(&ab) - value(&cd));
            assert_eq!(value(&sum), value(&ab) + value(&cd));
            let product: Expansion<64> = difference.mul(&a);
            assert_eq!(
                value(&product) << 1074,
                value(&difference) * value(&a.expansion())
            );
            check(&ab);
            check(&sum);
            check(&difference);
            check(&product);
            let zero: Expansion<32> = sum.sub(&sum);
            assert_eq!((zero.sign(), zero.len), (Ordering::Equal, 0));
            let still_zero: Expansion<128> = zero.mul(&a);
            assert_eq!(still_zero.len, 0);
        }
    }
}
