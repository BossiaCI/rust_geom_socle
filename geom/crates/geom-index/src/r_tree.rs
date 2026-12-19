// SPDX-License-Identifier: MIT OR Apache-2.0
//! R-tree: sort-tile-recursive loading, R*-tree insertion (without forced reinsertion).

use alloc::vec::{self, Vec};
use core::{array, fmt, mem, slice};

use geom_core::num::{Real, Scalar};
use geom_core::{Aabb, Point};

use crate::SpatialIndex;
use crate::nearest::{Nearest, One, Radius, Several, compare};

/// Most children of a node. 8 is faster than 12 and 16, for insertion and nearest items.
const MAX: usize = 8;
/// Fewest children of a node, except the root.
const MIN: usize = 3;
/// No tree can be higher: a node has at least `MIN` children of more than 8 bytes.
const MAX_HEIGHT: usize = 40;

/// Boxes with a value each, in a tree that can change.
///
/// To index shapes, use their [bounding box](geom_core::BoundingBox), and the shape itself
/// or its number as the value. Queries then compare boxes: check the shapes they return, or
/// use [`nearest_by`](Self::nearest_by).
#[derive(Clone)]
pub struct RTree<T, V, const N: usize = 2> {
    root: Node<T, V, N>,
    len: usize,
}

type Entry<T, X, const N: usize> = (Aabb<T, N>, X);

/// All leaves are at the same depth.
#[derive(Clone)]
enum Node<T, V, const N: usize> {
    Leaf(Vec<Entry<T, V, N>>),
    Inner(Vec<Entry<T, Self, N>>),
}

impl<T, V, const N: usize> Default for RTree<T, V, N> {
    fn default() -> Self {
        Self {
            root: Node::Leaf(Vec::new()),
            len: 0,
        }
    }
}

impl<T: Scalar, V: fmt::Debug, const N: usize> fmt::Debug for RTree<T, V, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.search(|_| true)).finish()
    }
}

impl<T, V, const N: usize> RTree<T, V, N> {
    /// Index without any item.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

/// Smallest box around both, where NaN counts for nothing: it must not hide other boxes.
#[inline]
fn cover<T: Scalar, const N: usize>(a: &Aabb<T, N>, b: &Aabb<T, N>) -> Aabb<T, N> {
    let pick = |x: T, y: T, keep: bool| {
        if keep || y.partial_cmp(&y).is_none() {
            x
        } else {
            y
        }
    };
    let (a0, a1, b0, b1) = (a.min(), a.max(), b.min(), b.max());
    Aabb::from_corners(
        Point::new(array::from_fn(|i| pick(a0[i], b0[i], a0[i] <= b0[i]))),
        Point::new(array::from_fn(|i| pick(a1[i], b1[i], a1[i] >= b1[i]))),
    )
}

/// Box around entries. There is always at least one.
fn bounds<T: Scalar, X, const N: usize>(entries: &[Entry<T, X, N>]) -> Aabb<T, N> {
    let boxes = entries.iter().map(|(aabb, _)| *aabb);
    let origin = Point::origin();
    boxes
        .reduce(|a, b| cover(&a, &b))
        .unwrap_or_else(|| Aabb::from_corners(origin, origin))
}

fn covers<T: Scalar, const N: usize>(outer: &Aabb<T, N>, inner: &Aabb<T, N>) -> bool {
    (0..N).all(|i| outer.min()[i] <= inner.min()[i] && inner.max()[i] <= outer.max()[i])
}

fn area<T: Real, const N: usize>(aabb: &Aabb<T, N>) -> T {
    let size = aabb.size();
    size.as_array().iter().fold(T::one(), |a, b| a * *b)
}

fn common_area<T: Real, const N: usize>(a: &Aabb<T, N>, b: &Aabb<T, N>) -> T {
    a.intersection(b).map_or(T::zero(), |common| area(&common))
}

/// Distance along each axis, 0 inside, NaN if a coordinate is NaN.
#[inline]
fn gaps<T: Scalar, const N: usize>(aabb: &Aabb<T, N>, p: &Point<T, N>) -> impl Iterator<Item = T> {
    let (min, max) = (aabb.min(), aabb.max());
    (0..N).map(move |i| {
        if p[i] < min[i] {
            min[i] - p[i]
        } else if p[i] <= max[i] {
            T::zero()
        } else {
            p[i] - max[i]
        }
    })
}

/// Squared distance, 0 inside, NaN if a coordinate is NaN. Rounding keeps the order: it is
/// never more for a box than for another one inside it.
#[inline]
fn distance_squared<T: Scalar, const N: usize>(aabb: &Aabb<T, N>, p: &Point<T, N>) -> T {
    gaps(aabb, p).fold(T::zero(), |sum, gap| sum + gap * gap)
}

// Loading ---------------------------------------------------------------------------------

/// Cuts `len` entries into `count` parts of nearly equal sizes.
#[derive(Clone, Copy)]
struct Cut {
    len: usize,
    count: usize,
}

impl Cut {
    /// Children of a node whose own children hold up to `capacity` entries.
    fn new(len: usize, capacity: usize) -> Self {
        let count = len.div_ceil(capacity);
        Self { len, count }
    }

    /// Where a part starts. Written so as not to overflow.
    fn start(self, part: usize) -> usize {
        self.len / self.count * part + self.len % self.count * part / self.count
    }
}

/// Puts the entries of each future node together, in the order that [`build`] expects.
fn arrange<T: Scalar, V, const N: usize>(entries: &mut [Entry<T, V, N>], capacity: usize) {
    if entries.len() > MAX {
        let cut = Cut::new(entries.len(), capacity);
        tile(entries, cut, 0, cut.count, 0, capacity);
    }
}

/// Arranges the parts `first..last` of a node, whose entries these are: slices along one
/// axis, then each of them along the next axes.
fn tile<T: Scalar, V, const N: usize>(
    entries: &mut [Entry<T, V, N>],
    cut: Cut,
    first: usize,
    last: usize,
    axis: usize,
    capacity: usize,
) {
    let parts = last - first;
    if parts == 1 {
        return arrange(entries, capacity / MAX);
    }
    // Smallest number of slices such that slices ^ (remaining axes) ≥ parts.
    let remaining = u32::try_from(N.saturating_sub(axis)).unwrap_or(u32::MAX);
    let slices = (1..parts).find(|s| s.saturating_pow(remaining) >= parts);
    let slices = slices.unwrap_or(parts);
    let slices = Cut {
        len: parts,
        count: slices,
    };
    separate(entries, cut, first, slices, 0, slices.count, axis);
    let offset = cut.start(first);
    for slice in 0..slices.count {
        let (a, b) = (first + slices.start(slice), first + slices.start(slice + 1));
        let range = cut.start(a) - offset..cut.start(b) - offset;
        tile(&mut entries[range], cut, a, b, axis + 1, capacity);
    }
}

/// Moves entries so that each slice comes before the next one along the axis.
fn separate<T: Scalar, V, const N: usize>(
    entries: &mut [Entry<T, V, N>],
    cut: Cut,
    first: usize,
    slices: Cut,
    from: usize,
    to: usize,
    axis: usize,
) {
    if to - from < 2 {
        return;
    }
    let middle = from.midpoint(to);
    let position = |slice| cut.start(first + slices.start(slice));
    let pivot = position(middle) - position(from);
    entries.select_nth_unstable_by(pivot, |(a, _), (b, _)| compare_on(axis, a, b));
    let (before, after) = entries.split_at_mut(pivot);
    separate(before, cut, first, slices, from, middle, axis);
    separate(after, cut, first, slices, middle, to, axis);
}

/// Order along an axis: by smallest coordinate, then by largest.
fn compare_on<T: Scalar, const N: usize>(
    axis: usize,
    a: &Aabb<T, N>,
    b: &Aabb<T, N>,
) -> core::cmp::Ordering {
    if axis >= N {
        return core::cmp::Ordering::Equal; // Only in dimension 0.
    }
    compare(a.min()[axis], b.min()[axis]).then_with(|| compare(a.max()[axis], b.max()[axis]))
}

/// Tree of the next `len` entries, whose children hold up to `capacity` entries.
fn build<T: Scalar, V, const N: usize>(
    entries: &mut vec::IntoIter<Entry<T, V, N>>,
    len: usize,
    capacity: usize,
) -> Node<T, V, N> {
    if capacity == 1 {
        return Node::Leaf(entries.by_ref().take(len).collect());
    }
    let cut = Cut::new(len, capacity);
    let children = (0..cut.count).map(|i| {
        let len = cut.start(i + 1) - cut.start(i);
        let node = build(entries, len, capacity / MAX);
        (node.bounds(), node)
    });
    Node::Inner(children.collect())
}

// Changes ---------------------------------------------------------------------------------

impl<T: Scalar, V, const N: usize> Node<T, V, N> {
    fn len(&self) -> usize {
        match self {
            Self::Leaf(entries) => entries.len(),
            Self::Inner(children) => children.len(),
        }
    }

    fn bounds(&self) -> Aabb<T, N> {
        match self {
            Self::Leaf(entries) => bounds(entries),
            Self::Inner(children) => bounds(children),
        }
    }
}

impl<T: Real, V, const N: usize> Node<T, V, N> {
    /// Adds an entry. If the node becomes too large, returns a half of it.
    fn insert(&mut self, aabb: Aabb<T, N>, value: V) -> Option<Entry<T, Self, N>> {
        match self {
            Self::Leaf(entries) => entries.push((aabb, value)),
            Self::Inner(children) => {
                let best = choose(children, &aabb);
                let (child_box, child) = &mut children[best];
                if let Some(new) = child.insert(aabb, value) {
                    *child_box = child.bounds();
                    children.push(new);
                } else {
                    *child_box = cover(child_box, &aabb);
                }
            }
        }
        self.split_if_too_large()
    }

    fn split_if_too_large(&mut self) -> Option<Entry<T, Self, N>> {
        if self.len() <= MAX {
            return None;
        }
        let new = match self {
            Self::Leaf(entries) => Self::Leaf(split(entries)),
            Self::Inner(children) => Self::Inner(split(children)),
        };
        Some((new.bounds(), new))
    }

    fn remove(&mut self, aabb: &Aabb<T, N>, value: &V) -> Option<V>
    where
        V: PartialEq,
    {
        match self {
            Self::Leaf(entries) => {
                let found = entries.iter().position(|(b, v)| b == aabb && v == value)?;
                Some(entries.swap_remove(found).1)
            }
            Self::Inner(children) => {
                let mut candidates = children.iter_mut().enumerate();
                let (i, removed) = candidates.find_map(|(i, (child_box, child))| {
                    let removed = covers(child_box, aabb).then(|| child.remove(aabb, value))?;
                    Some((i, removed?))
                })?;
                if children[i].1.len() < MIN && children.len() > 1 {
                    // Merge the child with another one.
                    let (_, small) = children.swap_remove(i);
                    let best = choose(children, &small.bounds());
                    let (child_box, child) = &mut children[best];
                    let new = child.merge(small);
                    *child_box = child.bounds();
                    children.extend(new);
                } else {
                    let (child_box, child) = &mut children[i];
                    *child_box = child.bounds();
                }
                Some(removed)
            }
        }
    }

    /// Takes the children of a node of the same height.
    fn merge(&mut self, other: Self) -> Option<Entry<T, Self, N>> {
        match (&mut *self, other) {
            (Self::Leaf(a), Self::Leaf(b)) => a.extend(b),
            (Self::Inner(a), Self::Inner(b)) => a.extend(b),
            _ => unreachable!("all leaves are at the same depth"),
        }
        self.split_if_too_large()
    }
}

/// Child that suits a box best: the one that grows least, or just above the leaves, the one
/// whose common area with the others grows least.
fn choose<T: Real, V, const N: usize>(
    children: &[Entry<T, Node<T, V, N>, N>],
    aabb: &Aabb<T, N>,
) -> usize {
    let is_above_leaves = matches!(children.first(), Some((_, Node::Leaf(_))));
    let mut best = (0, None);
    for (i, (child, _)) in children.iter().enumerate() {
        let grown = cover(child, aabb);
        let size = area(child);
        let mut overlap = T::zero();
        if is_above_leaves && grown != *child {
            for (j, (other, _)) in children.iter().enumerate() {
                if j != i && grown.intersects(other) {
                    overlap = overlap + (common_area(&grown, other) - common_area(child, other));
                    if best.1.is_some_and(|[lowest, ..]: [T; 3]| overlap > lowest) {
                        break; // Already worse.
                    }
                }
            }
        }
        let cost = [overlap, area(&grown) - size, size];
        if best.1.is_none_or(|lowest| cost < lowest) {
            best = (i, Some(cost));
        }
    }
    best.0
}

/// Splits entries in two like the R*-tree: along the axis where the halves have the shortest
/// sides, then where they have the least in common. Returns the second half.
fn split<T: Real, X, const N: usize>(entries: &mut Vec<Entry<T, X, N>>) -> Vec<Entry<T, X, N>> {
    let mut best_axis = (0, None);
    for axis in 0..N {
        entries.sort_unstable_by(|(a, _), (b, _)| compare_on(axis, a, b));
        let sides = halves(entries).fold(T::zero(), |sum, (_, a, b)| {
            let [a, b] = [a.size(), b.size()].map(|s| {
                let sides = s.as_array().iter();
                sides.fold(T::zero(), |sum, side| sum + *side)
            });
            sum + a + b
        });
        if best_axis.1.is_none_or(|shortest| sides < shortest) {
            best_axis = (axis, Some(sides));
        }
    }
    entries.sort_unstable_by(|(a, _), (b, _)| compare_on(best_axis.0, a, b));
    let mut best = (entries.len() / 2, None);
    for (i, a, b) in halves(entries) {
        let cost = [common_area(&a, &b), area(&a) + area(&b)];
        if best.1.is_none_or(|lowest| cost < lowest) {
            best = (i, Some(cost));
        }
    }
    entries.split_off(best.0)
}

/// Ways to cut entries in two parts that are large enough: position, and boxes of the parts.
fn halves<T: Scalar, X, const N: usize>(
    entries: &[Entry<T, X, N>],
) -> impl Iterator<Item = (usize, Aabb<T, N>, Aabb<T, N>)> {
    let last = entries.len() - MIN;
    let mut before = bounds(&entries[..MIN]);
    // Boxes from each position to the end, the last position first.
    let mut after = Vec::with_capacity(last - MIN + 1);
    let mut aabb = bounds(&entries[last..]);
    after.push(aabb);
    for (entry, _) in entries[MIN..last].iter().rev() {
        aabb = cover(&aabb, entry);
        after.push(aabb);
    }
    (MIN..=last).map(move |i| {
        if i > MIN {
            before = cover(&before, &entries[i - 1].0);
        }
        (i, before, after[last - i])
    })
}

impl<T: Real, V, const N: usize> RTree<T, V, N> {
    /// Adds an item. The same item may be added several times.
    pub fn insert(&mut self, aabb: Aabb<T, N>, value: V) {
        self.len += 1;
        if let Some(new) = self.root.insert(aabb, value) {
            let old = mem::replace(&mut self.root, Node::Leaf(Vec::new()));
            self.root = Node::Inner(alloc::vec![(old.bounds(), old), new]);
        }
    }

    /// Removes an item equal to this one, and returns its value.
    pub fn remove(&mut self, aabb: &Aabb<T, N>, value: &V) -> Option<V>
    where
        V: PartialEq,
    {
        let removed = self.root.remove(aabb, value)?;
        self.len -= 1;
        if let Node::Inner(children) = &mut self.root
            && children.len() == 1
            && let Some((_, child)) = children.pop()
        {
            self.root = child;
        }
        Some(removed)
    }

    /// Nearest item, where a function gives the squared distance from the point to a value.
    ///
    /// The function must never return less than the squared distance to the box of the
    /// value. It is only called for some values. Values without a distance are ignored.
    ///
    /// ```
    /// use geom_core::{BoundingBox, ClosestPoint, Point, Segment};
    /// use geom_index::RTree;
    ///
    /// let mut streets = RTree::new();
    /// for [a, b] in [[[0.0, 0.0], [10.0, 10.0]], [[0.0, 5.0], [0.0, 9.0]]] {
    ///     let street = Segment::new(Point::new(a), Point::new(b));
    ///     streets.insert(street.bounding_box().unwrap(), street);
    /// }
    /// // Inside the box of the first street, but closer to the second one.
    /// let click = Point::new([1.0, 8.0]);
    /// let nearest = streets.nearest_by(click, |street| {
    ///     street.closest_point(click).map(|p| p.distance_squared(click))
    /// });
    /// assert_eq!(nearest.unwrap().1.start, Point::new([0.0, 5.0]));
    /// ```
    #[must_use]
    pub fn nearest_by(
        &self,
        point: Point<T, N>,
        mut distance_squared: impl FnMut(&V) -> Option<T>,
    ) -> Option<&(Aabb<T, N>, V)> {
        let mut found = One(None);
        self.root
            .visit_nearest(&point, &mut found, &mut |_, value| distance_squared(value));
        found.0.map(|(_, item)| item)
    }
}

// Queries ---------------------------------------------------------------------------------

/// Entries whose box satisfies a condition that holds for every box around them.
struct Search<'a, T, V, const N: usize, F> {
    accept: F,
    /// Children still to visit, from the root down. Only the first `height` are in use.
    path: [slice::Iter<'a, Entry<T, Node<T, V, N>, N>>; MAX_HEIGHT],
    height: usize,
    leaf: slice::Iter<'a, Entry<T, V, N>>,
}

impl<'a, T, V, const N: usize, F: Fn(&Aabb<T, N>) -> bool> Iterator for Search<'a, T, V, N, F> {
    type Item = &'a Entry<T, V, N>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(entry) = self.leaf.find(|(aabb, _)| (self.accept)(aabb)) {
                return Some(entry);
            }
            let children = self.path.get_mut(self.height.checked_sub(1)?)?;
            match children.find(|(aabb, _)| (self.accept)(aabb)) {
                None => self.height -= 1,
                Some((_, Node::Leaf(entries))) => self.leaf = entries.iter(),
                Some((_, Node::Inner(children))) => {
                    self.path[self.height] = children.iter();
                    self.height += 1;
                }
            }
        }
    }
}

impl<T, V, const N: usize> RTree<T, V, N> {
    fn search<F: Fn(&Aabb<T, N>) -> bool>(&self, accept: F) -> Search<'_, T, V, N, F> {
        let mut path = array::from_fn(|_| [].iter());
        let (height, leaf) = match &self.root {
            Node::Leaf(entries) => (0, entries.iter()),
            Node::Inner(children) => {
                path[0] = children.iter();
                (1, [].iter())
            }
        };
        Search {
            accept,
            path,
            height,
            leaf,
        }
    }
}

impl<T: Scalar, V, const N: usize> Node<T, V, N> {
    /// `measure` receives the squared distance to the box of a value, and the value.
    fn visit_nearest<'a>(
        &'a self,
        point: &Point<T, N>,
        found: &mut impl Nearest<'a, T, Entry<T, V, N>>,
        measure: &mut impl FnMut(T, &V) -> Option<T>,
    ) {
        match self {
            Self::Leaf(entries) => {
                for entry in entries {
                    let distance = distance_squared(&entry.0, point);
                    if found.accepts(distance)
                        && let Some(distance) = measure(distance, &entry.1)
                        && found.accepts(distance)
                    {
                        found.add(distance, entry);
                    }
                }
            }
            Self::Inner(children) => {
                // Nearest child first, so that the others are often skipped.
                let mut order = [(T::zero(), 0); MAX];
                let mut len = 0;
                for (i, (aabb, _)) in children.iter().enumerate() {
                    let distance = distance_squared(aabb, point);
                    if found.accepts(distance) {
                        let mut place = len;
                        while place > 0 && distance < order[place - 1].0 {
                            order[place] = order[place - 1];
                            place -= 1;
                        }
                        order[place] = (distance, i);
                        len += 1;
                    }
                }
                for (distance, i) in &order[..len] {
                    if !found.accepts(*distance) {
                        break;
                    }
                    children[*i].1.visit_nearest(point, found, measure);
                }
            }
        }
    }
}

impl<T: Real, V, const N: usize> SpatialIndex<T, N> for RTree<T, V, N> {
    type Item = (Aabb<T, N>, V);

    fn bulk_load(mut items: Vec<Self::Item>) -> Self {
        let len = items.len();
        let mut capacity = 1; // Of each child of the root.
        while len.div_ceil(capacity) > MAX {
            capacity *= MAX;
        }
        arrange(&mut items, capacity);
        let root = build(&mut items.into_iter(), len, capacity);
        Self { root, len }
    }

    fn len(&self) -> usize {
        self.len
    }

    fn iter(&self) -> impl Iterator<Item = &Self::Item> {
        self.search(|_| true)
    }

    fn query_aabb(&self, window: Aabb<T, N>) -> impl Iterator<Item = &Self::Item> {
        self.search(move |aabb| window.intersects(aabb))
    }

    fn within_radius(&self, center: Point<T, N>, radius: T) -> impl Iterator<Item = &Self::Item> {
        let radius = Radius::new(radius);
        self.search(move |aabb| radius.is_some_and(|radius| radius.reaches(gaps(aabb, &center))))
    }

    fn nearest(&self, point: Point<T, N>) -> Option<&Self::Item> {
        let mut found = One(None);
        self.root
            .visit_nearest(&point, &mut found, &mut |distance, _| Some(distance));
        found.0.map(|(_, item)| item)
    }

    fn nearest_k(&self, point: Point<T, N>, count: usize) -> Vec<&Self::Item> {
        let mut found = Several::new(count);
        self.root
            .visit_nearest(&point, &mut found, &mut |distance, _| Some(distance));
        found.into_sorted()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the whole structure: sizes, heights, boxes.
    fn check<V>(node: &Node<f64, V, 2>, is_root: bool) -> (usize, usize) {
        assert!(node.len() <= MAX);
        assert!(is_root || node.len() >= MIN, "{} children", node.len());
        match node {
            Node::Leaf(entries) => (0, entries.len()),
            Node::Inner(children) => {
                assert!(children.len() > 1);
                let mut total = 0;
                let mut heights = children.iter().map(|(aabb, child)| {
                    assert_eq!(*aabb, child.bounds());
                    let (height, len) = check(child, false);
                    total += len;
                    height
                });
                let height = heights.next().unwrap();
                assert!(heights.all(|h| h == height));
                (height + 1, total)
            }
        }
    }

    fn items(count: u32) -> Vec<Entry<f64, u32, 2>> {
        let coordinate = |i: u32, step: f64| (f64::from(i) * step).fract() * 100.0;
        let place = |i| Point::new([coordinate(i, 0.618_034), coordinate(i, 0.414_214)]);
        (0..count)
            .map(|i| (Aabb::from_corners(place(i), place(i)), i))
            .collect()
    }

    #[test]
    fn structure_after_loading() {
        for count in (0..600).chain([4095, 4096, 4097, 5000]) {
            let tree = RTree::bulk_load(items(count));
            let (_, total) = check(&tree.root, true);
            assert_eq!((total, tree.len()), (count as usize, count as usize));
        }
    }

    #[test]
    fn structure_after_changes() {
        let all = items(2000);
        let mut tree = RTree::new();
        for (i, (aabb, value)) in all.iter().enumerate() {
            tree.insert(*aabb, *value);
            assert_eq!(check(&tree.root, true).1, i + 1);
        }
        for (i, (aabb, value)) in all.iter().enumerate() {
            assert_eq!(tree.remove(aabb, value), Some(*value));
            assert_eq!(tree.remove(aabb, value), None);
            assert_eq!(check(&tree.root, true).1, all.len() - i - 1);
        }
        assert!(tree.is_empty());
    }

    /// The tree must stay lower than the fixed size of the path.
    #[test]
    fn path_is_long_enough() {
        let smallest = |height| (MIN as u128).pow(height) * 8;
        assert!(smallest(MAX_HEIGHT.try_into().unwrap()) > u128::from(u64::MAX));
    }
}
