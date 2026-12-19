// SPDX-License-Identifier: MIT OR Apache-2.0
//! Static k-d tree, without pointers: the median of a range is the root of its subtree.

use alloc::vec::Vec;
use core::cmp::Ordering;
use core::fmt;

use geom_core::num::{Real, Scalar};
use geom_core::{Aabb, Point};

use crate::SpatialIndex;
use crate::nearest::{Nearest, One, Radius, Several, compare};

/// Ranges up to this length are not divided.
const BUCKET: usize = 8;
/// No tree can be higher: each level halves the number of points.
const MAX_HEIGHT: usize = usize::BITS as usize;

/// Points with a value each, in a tree that cannot change.
///
/// Compared to an [`RTree`](crate::RTree) of points: half the memory or less. For maps and
/// moving objects, prefer the `RTree`.
#[derive(Clone)]
pub struct KdTree<T, V, const N: usize = 2> {
    /// In each range: smaller coordinates along the axis, median, larger coordinates.
    items: Vec<(Point<T, N>, V)>,
}

impl<T, V, const N: usize> Default for KdTree<T, V, N> {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

impl<T: fmt::Debug, V: fmt::Debug, const N: usize> fmt::Debug for KdTree<T, V, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(&self.items).finish()
    }
}

/// Range of points, and its depth in the tree.
type Range<'a, T, V, const N: usize> = (&'a [(Point<T, N>, V)], usize);

/// Axis that divides a range at this depth, or `None` if it is not divided.
#[inline]
fn axis<const N: usize>(len: usize, depth: usize) -> Option<usize> {
    if len <= BUCKET {
        return None;
    }
    depth.checked_rem(N) // In dimension 0, all points are equal.
}

fn arrange<T: Scalar, V, const N: usize>(items: &mut [(Point<T, N>, V)], depth: usize) {
    if let Some(axis) = axis::<N>(items.len(), depth) {
        let middle = items.len() / 2;
        let (before, _, after) =
            items.select_nth_unstable_by(middle, |(a, _), (b, _)| compare(a[axis], b[axis]));
        arrange(before, depth + 1);
        arrange(after, depth + 1);
    }
}

/// Points inside a box that satisfy a condition.
struct Search<'a, T, V, const N: usize, F> {
    window: Aabb<T, N>,
    accept: F,
    /// Ranges still to visit. Only the first `height` are in use.
    path: [Range<'a, T, V, N>; MAX_HEIGHT],
    height: usize,
    /// Points to check.
    bucket: &'a [(Point<T, N>, V)],
}

impl<'a, T: Scalar, V, const N: usize, F: Fn(&Point<T, N>) -> bool> Search<'a, T, V, N, F> {
    fn new(items: &'a [(Point<T, N>, V)], window: Aabb<T, N>, accept: F) -> Self {
        let mut path: [Range<'a, T, V, N>; MAX_HEIGHT] = [(&[], 0); MAX_HEIGHT];
        path[0] = (items, 0);
        Self {
            window,
            accept,
            path,
            height: 1,
            bucket: &[],
        }
    }
}

impl<'a, T: Scalar, V, const N: usize, F: Fn(&Point<T, N>) -> bool> Iterator
    for Search<'a, T, V, N, F>
{
    type Item = &'a (Point<T, N>, V);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            while let Some((item, rest)) = self.bucket.split_first() {
                self.bucket = rest;
                if (self.accept)(&item.0) {
                    return Some(item);
                }
            }
            self.height = self.height.checked_sub(1)?;
            let (mut items, mut depth) = self.path[self.height];
            // Down to a bucket, or to a median inside the window.
            while let Some(axis) = axis::<N>(items.len(), depth) {
                let middle = items.len() / 2;
                let x = items[middle].0[axis];
                let (before, after) = (&items[..middle], &items[middle + 1..]);
                depth += 1;
                // NaN is sorted last: a NaN median says nothing about the points before it.
                let use_before = x.partial_cmp(&self.window.min()[axis]) != Some(Ordering::Less);
                let use_after = x <= self.window.max()[axis];
                if use_before && use_after {
                    self.path[self.height] = (after, depth);
                    self.height += 1;
                    self.bucket = &items[middle..=middle];
                    self.path[self.height] = (before, depth);
                    self.height += 1;
                    items = &[];
                } else if use_before {
                    items = before;
                } else {
                    items = after;
                }
            }
            if !items.is_empty() {
                self.bucket = items;
            }
        }
    }
}

fn visit_nearest<'a, T: Scalar, V, const N: usize>(
    items: &'a [(Point<T, N>, V)],
    depth: usize,
    point: &Point<T, N>,
    found: &mut impl Nearest<'a, T, (Point<T, N>, V)>,
) {
    let mut check = |item: &'a (Point<T, N>, V)| {
        let distance = item.0.distance_squared(*point);
        if found.accepts(distance) {
            found.add(distance, item);
        }
    };
    let Some(axis) = axis::<N>(items.len(), depth) else {
        return items.iter().for_each(check);
    };
    let middle = items.len() / 2;
    check(&items[middle]);
    let gap = point[axis] - items[middle].0[axis];
    let (before, after) = (&items[..middle], &items[middle + 1..]);
    if gap > T::zero() {
        visit_nearest(after, depth + 1, point, found);
        if found.accepts(gap * gap) {
            visit_nearest(before, depth + 1, point, found);
        }
    } else {
        // Also if the median is NaN: only NaN follows.
        visit_nearest(before, depth + 1, point, found);
        if found.accepts(gap * gap) {
            visit_nearest(after, depth + 1, point, found);
        }
    }
}

impl<T: Real, V, const N: usize> SpatialIndex<T, N> for KdTree<T, V, N> {
    type Item = (Point<T, N>, V);

    fn bulk_load(mut items: Vec<Self::Item>) -> Self {
        arrange(&mut items, 0);
        Self { items }
    }

    fn len(&self) -> usize {
        self.items.len()
    }

    fn iter(&self) -> impl Iterator<Item = &Self::Item> {
        self.items.iter()
    }

    fn query_aabb(&self, window: Aabb<T, N>) -> impl Iterator<Item = &Self::Item> {
        let (min, max) = (window.min(), window.max());
        Search::new(&self.items, window, move |p| {
            (0..N).all(|i| min[i] <= p[i] && p[i] <= max[i])
        })
    }

    fn within_radius(&self, center: Point<T, N>, radius: T) -> impl Iterator<Item = &Self::Item> {
        // A little larger, since the comparison of distances rounds too.
        let margin = radius + radius * (T::EPSILON + T::EPSILON);
        let reach = geom_core::Vector::new([margin; N]);
        let window = Aabb::from_corners(center - reach, center + reach);
        let radius = Radius::new(radius);
        // Corners in the wrong order would give a window around everything.
        let items = radius.map_or(&[][..], |_| &self.items);
        Search::new(items, window, move |p| {
            let gaps = (0..N).map(|i| p[i] - center[i]);
            radius.is_some_and(|radius| radius.reaches(gaps))
        })
    }

    fn nearest(&self, point: Point<T, N>) -> Option<&Self::Item> {
        let mut found = One(None);
        visit_nearest(&self.items, 0, &point, &mut found);
        found.0.map(|(_, item)| item)
    }

    fn nearest_k(&self, point: Point<T, N>, count: usize) -> Vec<&Self::Item> {
        let mut found = Several::new(count);
        visit_nearest(&self.items, 0, &point, &mut found);
        found.into_sorted()
    }
}
