// SPDX-License-Identifier: MIT OR Apache-2.0
//! Curves that fill space: points with close positions on the curve tend to be close in space.
//!
//! Only the Hilbert curve never jumps: two successive cells share a side.
//!
//! Sorting items along a curve, then cutting the list into pieces of equal length, gives
//! compact groups: for files, tiles or parallel work.
//!
//! ```
//! use geom_core::Point;
//! use geom_index::curve;
//!
//! let mut points: Vec<Point<f64, 2>> = [[0.0, 0.0], [9.0, 9.0], [9.0, 0.0], [0.0, 9.0]]
//!     .map(Point::new)
//!     .to_vec();
//! curve::sort_by_hilbert(&mut points, |p| *p);
//! // Each point is a neighbor of the previous one.
//! assert!(points.windows(2).all(|p| p[0].distance(p[1]) == 9.0));
//! ```

use core::array;

use geom_core::num::Float;
use geom_core::{Aabb, Point};

/// Number of bits per coordinate of a [`cell`], so that the position on a curve fits in
/// 64 bits: 32 in 2D, 21 in 3D.
#[must_use]
pub const fn bits<const N: usize>() -> u32 {
    const { assert!(1 <= N && N <= 64, "a curve needs 1 to 64 dimensions") };
    #[allow(clippy::cast_possible_truncation)] // At most 64.
    let bits = 64 / N as u32;
    if bits < 32 { bits } else { 32 }
}

/// Cell of a point in a regular grid over a box, with 2^[`bits`] cells per axis.
///
/// Points outside the box, or NaN, get a cell on its side.
#[must_use]
pub fn cell<T: Float, const N: usize>(point: Point<T, N>, bounds: &Aabb<T, N>) -> [u32; N] {
    let last = u32::MAX >> (32 - bits::<N>());
    let count = f64::from(last) + 1.0;
    array::from_fn(|i| {
        let [mut p, mut min, mut max] = [point[i], bounds.min()[i], bounds.max()[i]].map(T::to_f64);
        if !(max - min).is_finite() {
            // Halves, so that the size of the box does not overflow.
            [p, min, max] = [p, min, max].map(|x| x / 2.0);
        }
        let position = (p - min) / (max - min) * count;
        // `as` rounds down, limits to the range of u32, and turns NaN into 0.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let cell = position as u32;
        cell.min(last)
    })
}

/// Position of a [`cell`] on the Z-order (Morton) curve. Bits beyond [`bits`] are ignored.
#[must_use]
pub fn z_order<const N: usize>(cell: [u32; N]) -> u64 {
    (0..bits::<N>()).rev().fold(0, |code, bit| {
        cell.iter()
            .fold(code, |code, x| code << 1 | u64::from(x >> bit & 1))
    })
}

/// Position of a [`cell`] on the Hilbert curve. Bits beyond [`bits`] are ignored.
///
/// Slower than [`z_order`], which jumps at times, but two successive cells always share a side.
#[must_use]
pub fn hilbert<const N: usize>(mut cell: [u32; N]) -> u64 {
    // J. Skilling, "Programming the Hilbert curve", AIP Conf. Proc. 707 (2004).
    let bits = bits::<N>();
    for bit in (1..bits).rev().map(|i| 1 << i) {
        let lower = bit - 1;
        for i in 0..N {
            if cell[i] & bit != 0 {
                cell[0] ^= lower;
            } else {
                let swap = (cell[0] ^ cell[i]) & lower;
                cell[0] ^= swap;
                cell[i] ^= swap;
            }
        }
    }
    // Gray code.
    for i in 1..N {
        cell[i] ^= cell[i - 1];
    }
    let last = cell[N - 1];
    let flip = (1..bits)
        .filter(|i| last >> i & 1 != 0)
        .fold(0, |flip, i| flip ^ ((1 << i) - 1));
    z_order(cell.map(|x| x ^ flip))
}

/// Sorts items along the Hilbert curve over the box around them.
pub fn sort_by_hilbert<T: Float, I, const N: usize>(
    items: &mut [I],
    position: impl Fn(&I) -> Point<T, N>,
) {
    let points = items.iter().map(&position);
    if let Some(bounds) = Aabb::from_points(points.filter(|p| p.is_finite())) {
        items.sort_by_cached_key(|item| hilbert(cell(position(item), &bounds)));
    }
}
