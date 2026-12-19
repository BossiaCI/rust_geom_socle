// SPDX-License-Identifier: MIT OR Apache-2.0
//! Nearest items found so far, radius of a search, and comparisons that accept NaN.

use alloc::collections::BinaryHeap;
use alloc::vec::Vec;
use core::cmp::Ordering;

use geom_core::num::{Real, Scalar};

/// Total order, as sorting requires: NaN comes last.
pub(crate) fn compare<T: Scalar>(a: T, b: T) -> Ordering {
    let is_nan = |x: T| x.partial_cmp(&x).is_none();
    a.partial_cmp(&b)
        .unwrap_or_else(|| is_nan(a).cmp(&is_nan(b)))
}

/// Radius of a search, also if its square overflows or is rounded to zero.
#[derive(Clone, Copy)]
pub(crate) struct Radius<T> {
    radius: T,
    /// Its square. `None` if it is too large or too small to be accurate.
    square: Option<T>,
}

impl<T: Real> Radius<T> {
    /// `None` if the radius is negative or NaN.
    pub(crate) fn new(radius: T) -> Option<Self> {
        let square = radius * radius;
        let is_accurate = square >= T::MIN_POSITIVE && square.is_finite();
        (radius >= T::zero()).then_some(Self {
            radius,
            square: is_accurate.then_some(square),
        })
    }

    /// Whether a place is not farther, given its distance along each axis, of any sign.
    /// Never if one is NaN.
    #[inline]
    pub(crate) fn reaches(&self, mut gaps: impl Iterator<Item = T>) -> bool {
        if let Some(square) = self.square {
            return gaps.fold(T::zero(), |sum, gap| sum + gap * gap) <= square;
        }
        // Compares to 1 instead, after a division that makes no sense for 0 and infinity.
        let can_divide = self.radius > T::zero() && self.radius.is_finite();
        let mut sum = T::zero();
        gaps.all(|gap| {
            if can_divide {
                let part = gap / self.radius;
                sum = sum + part * part;
            }
            gap.abs() <= self.radius && sum <= T::one()
        })
    }
}

/// Keeps the nearest items among those it receives.
pub(crate) trait Nearest<'a, T, I> {
    /// Whether an item at this squared distance would be kept. Never for NaN.
    fn accepts(&self, distance: T) -> bool;

    /// Adds an item that [`Self::accepts`] accepts.
    fn add(&mut self, distance: T, item: &'a I);
}

/// The nearest item.
pub(crate) struct One<'a, T, I>(pub(crate) Option<(T, &'a I)>);

impl<'a, T: Scalar, I> Nearest<'a, T, I> for One<'a, T, I> {
    #[inline]
    fn accepts(&self, distance: T) -> bool {
        match &self.0 {
            Some((best, _)) => distance < *best,
            None => distance >= T::zero(),
        }
    }

    #[inline]
    fn add(&mut self, distance: T, item: &'a I) {
        self.0 = Some((distance, item));
    }
}

/// The nearest items, up to a number of them.
pub(crate) struct Several<'a, T, I> {
    count: usize,
    /// The farthest first.
    items: BinaryHeap<Ranked<'a, T, I>>,
}

struct Ranked<'a, T, I>(T, &'a I);

impl<T: Scalar, I> Ord for Ranked<'_, T, I> {
    fn cmp(&self, other: &Self) -> Ordering {
        compare(self.0, other.0)
    }
}

impl<T: Scalar, I> PartialOrd for Ranked<'_, T, I> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: Scalar, I> PartialEq for Ranked<'_, T, I> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl<T: Scalar, I> Eq for Ranked<'_, T, I> {}

impl<'a, T: Scalar, I> Several<'a, T, I> {
    pub(crate) fn new(count: usize) -> Self {
        Self {
            count,
            items: BinaryHeap::new(),
        }
    }

    /// Nearest first.
    pub(crate) fn into_sorted(self) -> Vec<&'a I> {
        let items = self.items.into_sorted_vec();
        items.into_iter().map(|Ranked(_, item)| item).collect()
    }
}

impl<'a, T: Scalar, I> Nearest<'a, T, I> for Several<'a, T, I> {
    #[inline]
    fn accepts(&self, distance: T) -> bool {
        if self.items.len() < self.count {
            distance >= T::zero()
        } else {
            self.items
                .peek()
                .is_some_and(|farthest| distance < farthest.0)
        }
    }

    fn add(&mut self, distance: T, item: &'a I) {
        if self.items.len() == self.count {
            self.items.pop();
        }
        self.items.push(Ranked(distance, item));
    }
}
