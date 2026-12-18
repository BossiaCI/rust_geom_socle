// SPDX-License-Identifier: MIT OR Apache-2.0
//! Distances between two lists of points.

use alloc::vec::Vec;

use geom_core::Point;
use geom_core::num::Float;

/// Discrete Hausdorff distance: the largest distance from a point of a list to the closest
/// point of the other.
///
/// Only the points count, not the segments between them: add points to long segments to get
/// closer to the distance between the lines. `None` if a list is empty or if a coordinate is
/// infinite or NaN. In O(n m).
#[must_use]
pub fn hausdorff_distance<T: Float, const N: usize>(
    a: &[Point<T, N>],
    b: &[Point<T, N>],
) -> Option<T> {
    check(a, b)?;
    let farthest = |from: &[Point<T, N>], to: &[Point<T, N>]| {
        from.iter().fold(T::zero(), |farthest, p| {
            let closest = to.iter().map(|q| p.distance(*q)).reduce(T::min);
            farthest.max(closest.unwrap_or(farthest))
        })
    };
    Some(farthest(a, b).max(farthest(b, a)))
}

/// Discrete Fréchet distance: the shortest leash that lets a person and a dog walk from the
/// first to the last point of their lists, without going back.
///
/// Unlike [`hausdorff_distance`], it depends on the order of the points. Same limits. In
/// O(n m) time and O(m) memory.
#[must_use]
pub fn frechet_distance<T: Float, const N: usize>(
    a: &[Point<T, N>],
    b: &[Point<T, N>],
) -> Option<T> {
    check(a, b)?;
    // Shortest leash to reach each point of b, with the person at the current point of a.
    let mut leash: Vec<T> = Vec::with_capacity(b.len());
    for (i, p) in a.iter().enumerate() {
        let mut diagonal = None; // Both at their previous point.
        for (j, q) in b.iter().enumerate() {
            let behind = leash.get(j).copied(); // Only the person was at the previous point.
            let left = if j > 0 {
                leash.get(j - 1).copied()
            } else {
                None
            };
            let reached = [behind, left, diagonal]
                .into_iter()
                .flatten()
                .reduce(T::min);
            let distance = reached.map_or(p.distance(*q), |r| r.max(p.distance(*q)));
            diagonal = behind;
            if i == 0 {
                leash.push(distance)
            } else {
                leash[j] = distance
            }
        }
    }
    leash.last().copied()
}

fn check<T: Float, const N: usize>(a: &[Point<T, N>], b: &[Point<T, N>]) -> Option<()> {
    let is_valid =
        |points: &[Point<T, N>]| !points.is_empty() && points.iter().all(|p| p.is_finite());
    (is_valid(a) && is_valid(b)).then_some(())
}
