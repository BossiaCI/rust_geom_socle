// SPDX-License-Identifier: MIT OR Apache-2.0
//! Buffers: what is within a distance of a geometry, or of what is outside it.
//!
//! The buffer of a polygon is made of the polygon, a rectangle on each side, and a join on each
//! outer corner. The sum of their outlines turns, around each point, as many times as there
//! are of these parts over it. Boolean operations then find where this number is not zero.
//! Most of these outlines cancel each other, so that only the sides moved outwards and the
//! joins are really built. The same sum gives negative distances: the parts are then inside
//! the polygon, and count negatively.
//!
//! If the distance is larger than the sides, many parts cover the same place, and their outlines
//! cross too many times. The sides are then grouped in short lines, whose buffers are joined
//! with their neighbors, then with larger groups, until these are larger than the distance.

use alloc::vec::Vec;
use core::mem;

use geom_core::num::{ExactPredicates, Float, Orientation, Predicate};
use geom_core::{
    Aabb, Geometry, GeometryCollection, LineString, MultiLineString, MultiPoint, MultiPolygon,
    Point2, Polygon, Segment, Vector,
};
use geom_index::curve::sort_by_hilbert;

use crate::boolean::surface_inside;
use crate::exact::{in_domain, orient};
use crate::{Error, PrecisionModel, SidePoints, convex_hull, union_all};

/// Shape of a buffer around outer corners.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Join<T> {
    /// Arc of a circle.
    Round,
    /// Sides are extended until they meet. If this point is farther from the corner than
    /// `limit` times the distance of the buffer, same as `Bevel`.
    Miter {
        /// 5 is a usual value: it cuts corners sharper than 23°.
        limit: T,
    },
    /// Straight line between the two sides.
    Bevel,
}

/// Shape of a buffer at the ends of lines, and around points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cap {
    /// Half a circle; a circle around points.
    Round,
    /// Nothing beyond the end; nothing around points.
    Flat,
    /// Half a square; a square around points.
    Square,
}

/// Shape of the outline of a buffer. By default, everything is round, with 8 segments per
/// quarter of a circle, like in JTS and PostGIS.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BufferStyle<T> {
    /// At corners.
    pub join: Join<T>,
    /// At the ends of lines.
    pub cap: Cap,
    /// Number of segments for a quarter of a circle, at least 1. Their ends are on the circle:
    /// with 8 of them, the buffer is at most 0.5% too narrow, and 0.03% with 32. Twice as much
    /// around details smaller than these segments, which are merged.
    pub quarter_segments: u16,
}

impl<T> Default for BufferStyle<T> {
    fn default() -> Self {
        Self {
            join: Join::Round,
            cap: Cap::Round,
            quarter_segments: 8,
        }
    }
}

/// Buffers of geometries of all types.
pub trait Buffer<T: Float + ExactPredicates> {
    /// Adds the outlines of this geometry. Not to be called directly.
    #[doc(hidden)]
    fn add_to(&self, parts: &mut Parts<T>);

    /// Every point within this distance of the geometry. With a negative distance, what remains
    /// of surfaces without the points within this distance of their outside: nothing for lines
    /// and points.
    ///
    /// Polygons must be [valid](crate::Validate); those of a collection may overlap. The result
    /// is valid. Arcs are replaced by segments: see [`BufferStyle`].
    ///
    /// With other joins than [`Join::Round`], slow if the distance is much larger than the
    /// details of the geometry: [simplify](crate::SimplifyTopology) it first.
    ///
    /// # Errors
    ///
    /// - [`Error::InvalidDistance`] if the distance is infinite or NaN.
    /// - Those of [`split_at_intersections`](crate::split_at_intersections), mostly
    ///   [`Error::OutsideDomain`] if a coordinate is NaN or too large.
    ///
    /// ```
    /// use geom_algo::{Buffer, BufferStyle, Cap, Join};
    /// use geom_core::{Area, LineString, Point};
    ///
    /// let road = LineString::new([[0.0, 0.0], [9.0, 0.0], [9.0, 5.0]].map(Point::new).to_vec())?;
    /// let style = BufferStyle {
    ///     join: Join::Miter { limit: 5.0 },
    ///     cap: Cap::Flat,
    ///     ..BufferStyle::default()
    /// };
    /// assert_eq!(road.buffer_with(1.0, &style)?.area(), 28.0);
    /// // Round ends and corners, by default.
    /// let area = road.buffer(1.0)?.area();
    /// assert!(30.8 < area && area < 30.93);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    fn buffer(&self, distance: T) -> Result<MultiPolygon<T>, Error> {
        self.buffer_with(distance, &BufferStyle::default())
    }

    /// Same as [`buffer`](Self::buffer), with a choice of shapes for corners and ends.
    ///
    /// # Errors
    ///
    /// See [`buffer`](Self::buffer).
    fn buffer_with(&self, distance: T, style: &BufferStyle<T>) -> Result<MultiPolygon<T>, Error> {
        if !distance.is_finite() {
            return Err(Error::InvalidDistance);
        }
        let mut parts = Parts::default();
        self.add_to(&mut parts);
        let rings = parts.polygons.iter().flat_map(Polygon::rings);
        let on_lines = parts.lines.iter().flatten().chain(&parts.points);
        if !in_domain(rings.flat_map(|ring| ring.points()).chain(on_lines)) {
            return Err(Error::OutsideDomain);
        }
        if distance == T::zero() {
            return union_all(&parts.polygons, PrecisionModel::Floating);
        }
        if distance < T::zero() && parts.polygons.len() > 1 {
            // Common sides are not limits of the surface.
            parts.polygons = union_all(&parts.polygons, PrecisionModel::Floating)?.0;
        }
        let mut outline = Outline::new(distance, style);
        for polygon in parts.polygons {
            for ring in polygon.oriented().rings() {
                outline.add_surface(&ring.points()[1..]);
            }
        }
        if distance > T::zero() {
            parts.lines.iter().for_each(|line| outline.add_line(line));
            outline.add_points(parts.points);
        }
        outline.add_groups()?;
        surface_inside(&outline.segments)
    }
}

/// Parts of a geometry. Public only because it is in a hidden method of [`Buffer`].
#[derive(Debug)]
pub struct Parts<T> {
    points: Vec<Point2<T>>,
    lines: Vec<Vec<Point2<T>>>,
    polygons: Vec<Polygon<T>>,
}

impl<T> Default for Parts<T> {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            lines: Vec::new(),
            polygons: Vec::new(),
        }
    }
}

impl<T: Float + ExactPredicates> Buffer<T> for Point2<T> {
    fn add_to(&self, parts: &mut Parts<T>) {
        parts.points.push(*self);
    }
}

impl<T: Float + ExactPredicates> Buffer<T> for LineString<T> {
    fn add_to(&self, parts: &mut Parts<T>) {
        let mut points = self.points().to_vec();
        points.dedup();
        match points[..] {
            [] => {}
            [p] => parts.points.push(p),
            _ => parts.lines.push(points),
        }
    }
}

impl<T: Float + ExactPredicates> Buffer<T> for Polygon<T> {
    fn add_to(&self, parts: &mut Parts<T>) {
        parts.polygons.push(self.clone());
    }
}

macro_rules! buffer_parts {
    ($($type:ident)*) => {$(
        impl<T: Float + ExactPredicates> Buffer<T> for $type<T> {
            fn add_to(&self, parts: &mut Parts<T>) {
                self.0.iter().for_each(|part| part.add_to(parts));
            }
        }
    )*};
}
buffer_parts!(MultiPoint MultiLineString MultiPolygon GeometryCollection);

impl<T: Float + ExactPredicates> Buffer<T> for Geometry<T> {
    fn add_to(&self, parts: &mut Parts<T>) {
        match self {
            Self::Point(g) => g.add_to(parts),
            Self::LineString(g) => g.add_to(parts),
            Self::Polygon(g) => g.add_to(parts),
            Self::MultiPoint(g) => g.add_to(parts),
            Self::MultiLineString(g) => g.add_to(parts),
            Self::MultiPolygon(g) => g.add_to(parts),
            Self::GeometryCollection(g) => g.add_to(parts),
            // `Geometry` is non-exhaustive: a variant added there must be added here.
            _ => unreachable!("every geometry is made of points, lines and polygons"),
        }
    }
}

// --- Outlines -----------------------------------------------------------------------------

struct Outline<'a, T> {
    distance: T,
    style: &'a BufferStyle<T>,
    /// Unit vectors at regular angles, counterclockwise from the positive x axis. Arcs have
    /// their points in these directions, to be the same for all shapes.
    directions: Vec<Vector<T, 2>>,
    /// Number of directions in a quarter of a turn.
    quarter: u16,
    segments: Vec<Segment<T>>,
    /// Closed outlines to join together first, each with a point close to it. They are
    /// counterclockwise, even if the distance is negative.
    groups: Vec<(Point2<T>, Vec<Segment<T>>)>,
}

/// Part of a line, by the length of its sides compared with the distance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Long sides.
    Sides,
    Group,
    /// Sides that are all in the space of a segment of an arc.
    Cluster,
}

/// Closed outlines, and the box around the points of their groups.
type Joined<T> = (Vec<Segment<T>>, Option<Aabb<T>>);

/// Side of a ring.
struct Side<T> {
    start: Point2<T>,
    end: Point2<T>,
    length: T,
    /// Unit vector from the side to the same one moved: to its right if the distance is
    /// positive.
    away: Vector<T, 2>,
    /// Same direction, with the length of the distance.
    shift: Vector<T, 2>,
}

/// Quarter turn to the left.
fn turned<T: Float>(v: Vector<T, 2>) -> Vector<T, 2> {
    Vector::new([-v.y(), v.x()])
}

fn cross<T: Float>(a: Vector<T, 2>, b: Vector<T, 2>) -> T {
    a.x() * b.y() - a.y() * b.x()
}

impl<'a, T: Float + ExactPredicates> Outline<'a, T> {
    fn new(distance: T, style: &'a BufferStyle<T>) -> Self {
        let count = style.quarter_segments.max(1);
        let step = T::PI / T::from_f64(2.0 * f64::from(count));
        let quarter: Vec<_> = (0..count)
            .map(|i| {
                let (sin, cos) = (step * T::from_f64(f64::from(i))).sin_cos();
                Vector::new([cos, sin])
            })
            .collect();
        let mut directions = quarter;
        for i in 0..3 * usize::from(count) {
            let v = directions[i];
            directions.push(turned(v));
        }
        Self {
            distance,
            style,
            directions,
            quarter: count,
            segments: Vec::new(),
            groups: Vec::new(),
        }
    }

    /// Adds an outline through these points.
    fn add_path(&mut self, path: &[Point2<T>]) {
        let segments = path.windows(2).map(|p| Segment::new(p[0], p[1]));
        self.segments.extend(segments.filter(|s| s.start != s.end));
    }

    /// Point at some distance of another one.
    fn moved(p: Point2<T>, by: Vector<T, 2>) -> Point2<T> {
        // Numbers too small for the predicates do not matter.
        (p + by).map(|x| {
            if x.abs() < T::one() && !x.is_in_domain(Predicate::Orient2d) {
                T::zero()
            } else {
                x
            }
        })
    }

    fn add_point(&mut self, center: Point2<T>) {
        match self.style.cap {
            Cap::Flat => {}
            Cap::Round => self.add_around(center, self.distance, |outline| {
                outline.add_disc(center);
            }),
            Cap::Square => {
                let d = self.distance;
                let corners = [[-d, -d], [d, -d], [d, d], [-d, d], [-d, -d]];
                let path = corners.map(|c| Self::moved(center, Vector::new(c)));
                self.add_around(center, d, |outline| outline.add_path(&path));
            }
        }
    }

    fn add_disc(&mut self, center: Point2<T>) {
        let shifts = self.directions.iter().map(|v| *v * self.distance);
        let mut path: Vec<_> = shifts.map(|v| Self::moved(center, v)).collect();
        path.extend(path.first().copied());
        self.add_path(&path);
    }

    /// Adds discs, or squares, around points.
    fn add_points(&mut self, mut points: Vec<Point2<T>>) {
        if self.style.cap == Cap::Round {
            sort_by_hilbert(&mut points, |p| *p);
        }
        let mut rest = &points[..];
        while let Some(first) = rest.first() {
            let is_round = self.style.cap == Cap::Round;
            let count = if is_round { self.close_points(rest) } else { 1 };
            if count >= 3 {
                self.add_cluster(&rest[..count]);
                rest = &rest[count..];
            } else {
                self.add_point(*first);
                rest = &rest[1..];
            }
        }
    }

    /// Half of the angle of a segment of an arc.
    fn half_step(&self) -> T {
        T::PI / T::from_f64(4.0 * f64::from(self.quarter))
    }

    /// Number of points, from the first, that are as close to each other as the points of an
    /// arc.
    fn close_points(&self, points: &[Point2<T>]) -> usize {
        let largest = self.distance.abs() * self.half_step().sin() * T::from_f64(2.0);
        let Some(first) = points.first() else {
            return 0;
        };
        let [mut min, mut max] = [*first; 2];
        let is_close = |p: &&Point2<T>| {
            min = Point2::new([min.x().min(p.x()), min.y().min(p.y())]);
            max = Point2::new([max.x().max(p.x()), max.y().max(p.y())]);
            (max - min).x().hypot((max - min).y()) <= largest
        };
        points.iter().take_while(is_close).count()
    }

    /// Cuts a line where groups of short sides start and end. Returns the number of sides of
    /// each part.
    fn parts(&self, points: &[Point2<T>], is_ring: bool) -> Vec<(usize, Part)> {
        let sides = points.len() - 1;
        if self.style.join != Join::Round {
            // Other joins may go beyond the distance: they depend on both sides of the corner.
            return alloc::vec![(sides, Part::Sides)];
        }
        let largest = self.distance.abs() + self.distance.abs();
        // Groups have round ends, which would go beyond a flat end less than twice the distance
        // away. Number of points, from each one, that are far enough.
        let mut far = alloc::vec![points.len(); points.len()];
        if !is_ring && self.style.cap == Cap::Flat {
            let mut count = 0;
            for (i, p) in points.iter().enumerate().rev() {
                let ends = [points[0], points[sides]].map(|end| *p - end);
                let is_far = ends.iter().all(|v| v.x().hypot(v.y()) > largest);
                count = if is_far { count + 1 } else { 0 };
                far[i] = count;
            }
        }
        let mut parts: Vec<(usize, Part)> = Vec::new();
        let mut start = 0;
        while start < sides {
            let most = far[start].max(1) - 1;
            // Clusters have round ends: the first and last sides stay out of them if the ends
            // are square.
            let is_square = !is_ring && self.style.cap == Cap::Square;
            let close = if is_square && start == 0 {
                0
            } else {
                let last = (start + most).min(sides - usize::from(is_square));
                self.close_points(&points[start..=last.max(start)]).max(1) - 1
            };
            let mut length = T::zero();
            let is_short = |side: &&[Point2<T>]| {
                let along = side[1] - side[0];
                length = length + along.x().hypot(along.y());
                length <= largest
            };
            let next = points[start..].windows(2).take(most.min(8));
            let short = next.take_while(is_short).count();
            let (count, part) = if close >= 3 {
                (close, Part::Cluster)
            } else if short >= 4 {
                (short, Part::Group)
            } else {
                (short.max(1), Part::Sides)
            };
            match parts.last_mut() {
                Some((total, Part::Sides)) if part == Part::Sides => *total += count,
                _ => parts.push((count, part)),
            }
            start += count;
        }
        parts
    }

    /// Adds what is close to a ring, without repeated points, and its surface on the left.
    fn add_surface(&mut self, ring: &[Point2<T>]) {
        let points: Vec<_> = ring.iter().rev().take(1).chain(ring).copied().collect();
        let mut is_in_group = Vec::with_capacity(ring.len());
        let mut start = 0;
        for (count, part) in self.parts(&points, true) {
            is_in_group.resize(start + count, part != Part::Sides);
            let part_points = &points[start..=start + count];
            match part {
                Part::Sides => {}
                Part::Group => self.add_group(part_points, [Cap::Round; 2]),
                Part::Cluster => self.add_cluster(part_points),
            }
            start += count;
        }
        self.add_ring(ring, |_| None, |i| is_in_group[i]);
    }

    /// Outlines of something else, as a group.
    fn add_around(&mut self, center: Point2<T>, distance: T, add: impl FnOnce(&mut Self)) {
        let before = (self.distance, mem::take(&mut self.segments));
        self.distance = distance;
        add(self);
        let group;
        (self.distance, group) = (before.0, mem::replace(&mut self.segments, before.1));
        self.groups.push((center, group));
    }

    fn add_group(&mut self, points: &[Point2<T>], caps: [Cap; 2]) {
        let center = points[points.len() / 2];
        self.add_around(center, self.distance.abs(), |outline| {
            outline.add_part(points, caps);
        });
    }

    /// Adds points that are close to each other, and what is between them, as their convex hull.
    ///
    /// What is at a distance r of a side of the hull, whose ends are at most c apart, is at
    /// √(r² + c²/4) of one of them at most. For this to be the distance of the buffer, r is the
    /// one of the middle of the segments of arcs, since c is their length.
    fn add_cluster(&mut self, points: &[Point2<T>]) {
        let distance = self.distance.abs() * self.half_step().cos();
        // Coordinates outside the domain are found later.
        let hull = convex_hull(points, SidePoints::Skip).unwrap_or_else(|| points.to_vec());
        self.add_around(points[0], distance, |outline| match hull[..] {
            [] => {}
            [point] => outline.add_disc(point),
            [_, _] => outline.add_part(&hull, [Cap::Round; 2]),
            _ => outline.add_ring(&hull, |_| None, |_| false),
        });
    }

    /// Joins the groups, and adds the result.
    fn add_groups(&mut self) -> Result<(), Error> {
        let mut groups = mem::take(&mut self.groups);
        sort_by_hilbert(&mut groups, |(p, _)| *p);
        let (segments, _) = self.joined(&groups)?;
        if self.distance > T::zero() {
            self.segments.extend(segments);
        } else {
            let back = segments.iter().map(|s| Segment::new(s.end, s.start));
            self.segments.extend(back);
        }
        Ok(())
    }

    /// Outlines of neighboring groups, and the box around their points.
    fn joined(&self, groups: &[(Point2<T>, Vec<Segment<T>>)]) -> Result<Joined<T>, Error> {
        let (segments, window) = if groups.len() <= 2 {
            let segments = groups.iter().flat_map(|(_, segments)| segments);
            let window = Aabb::from_points(groups.iter().map(|(p, _)| *p));
            (segments.copied().collect(), window)
        } else {
            let (left, right) = groups.split_at(groups.len() / 2);
            let ((mut segments, a), (others, b)) = (self.joined(left)?, self.joined(right)?);
            segments.extend(others);
            (segments, a.zip(b).map(|(a, b)| a.union(&b)))
        };
        let largest = self.distance.abs() * T::from_f64(8.0);
        let is_small = window.is_some_and(|w| {
            let size = w.max() - w.min();
            size.x() <= largest && size.y() <= largest
        });
        if groups.len() < 2 || !is_small {
            return Ok((segments, window));
        }
        let surface = surface_inside(&segments)?;
        let rings = surface.0.iter().flat_map(Polygon::rings);
        Ok((rings.flat_map(|ring| ring.segments()).collect(), window))
    }

    /// Adds what is around a line, without repeated points.
    fn add_line(&mut self, points: &[Point2<T>]) {
        let last = points.len() - 1;
        let back = points.iter().rev().copied();
        let is_closed = points[0] == points[last] && last > 2;
        let parts = self.parts(points, is_closed);
        if is_closed && matches!(parts[..], [(_, Part::Sides)]) {
            // Both sides of a ring.
            self.add_ring(&points[1..], |_| None, |_| false);
            self.add_ring(&back.skip(1).collect::<Vec<_>>(), |_| None, |_| false);
            return;
        }
        let mut start = 0;
        for (count, part) in parts {
            let end = start + count;
            let is_end = [start == 0 && !is_closed, end == last && !is_closed];
            let caps = is_end.map(|is_end| if is_end { self.style.cap } else { Cap::Round });
            let points = &points[start..=end];
            match part {
                Part::Sides => self.add_part(points, caps),
                Part::Group => self.add_group(points, caps),
                Part::Cluster => self.add_cluster(points),
            }
            start = end;
        }
    }

    /// Adds what is around a line, or a part of it, without looking for groups.
    fn add_part(&mut self, points: &[Point2<T>], caps: [Cap; 2]) {
        // There and back. The ends are the corners 0 and `last`.
        let last = points.len() - 1;
        let back = points.iter().rev().skip(1);
        let around: Vec<_> = points.iter().chain(back).copied().collect();
        let cap = |i| match i {
            0 => Some(caps[0]),
            i if i == last => Some(caps[1]),
            _ => None,
        };
        self.add_ring(&around[..2 * last], cap, |_| false);
    }

    /// Adds a ring, with its surface on the left, moved to the right. `cap` is for the points
    /// that are ends of a line. Sides of groups, which each end at the point of the same
    /// position, are not moved.
    fn add_ring(
        &mut self,
        ring: &[Point2<T>],
        cap: impl Fn(usize) -> Option<Cap>,
        is_in_group: impl Fn(usize) -> bool,
    ) {
        // Each side ends at the point of the same position.
        let previous = ring.iter().cycle().skip(ring.len().saturating_sub(1));
        let sides = previous.zip(ring).enumerate().map(|(i, (start, end))| {
            // A quarter of the side: its length may be beyond the largest number.
            let [a, b] = [start, end].map(|p| p.map(|x| x * T::from_f64(0.25)));
            let along = b - a;
            let length = along.x().hypot(along.y());
            let unit = along / length;
            let is_outside = self.distance > T::zero();
            let away = if is_outside {
                Vector::new([unit.y(), -unit.x()])
            } else {
                Vector::new([-unit.y(), unit.x()])
            };
            let side = Side {
                start: *start,
                end: *end,
                length: length * T::from_f64(4.0),
                away,
                shift: away * self.distance.abs(),
            };
            (i, side)
        });
        let sides: Vec<_> = sides.filter(|(_, side)| side.start != side.end).collect();
        let mut path = Vec::new();
        let following = sides.iter().cycle().skip(1);
        for ((i, side), (j, next)) in sides.iter().zip(following) {
            let corner = side.end;
            match (cap(*i), is_in_group(*i), is_in_group(*j)) {
                (Some(cap), ..) => self.add_cap(&mut path, side, cap),
                (None, false, false) => self.add_corner(&mut path, side, next),
                // The ends of groups are round: no join here.
                (None, false, true) => path.extend([Self::moved(corner, side.shift), corner]),
                (None, true, false) => path.extend([corner, Self::moved(corner, next.shift)]),
                (None, true, true) => path.push(corner),
            }
        }
        path.extend(path.first().copied());
        self.add_path(&path);
    }

    fn add_cap(&self, path: &mut Vec<Point2<T>>, side: &Side<T>, cap: Cap) {
        let (end, shift) = (side.end, side.shift);
        path.push(Self::moved(end, shift));
        match cap {
            Cap::Flat => {}
            Cap::Round => self.add_arc(path, end, side.away, -side.away),
            Cap::Square => {
                let forward = turned(shift);
                path.extend([shift, -shift].map(|v| Self::moved(end, v + forward)));
            }
        }
        path.push(Self::moved(end, -shift));
    }

    /// Adds what is between two sides moved.
    fn add_corner(&self, path: &mut Vec<Point2<T>>, side: &Side<T>, next: &Side<T>) {
        let (corner, u, v) = (side.end, side.shift, next.shift);
        let outer = if self.distance > T::zero() {
            Orientation::CounterClockwise
        } else {
            Orientation::Clockwise
        };
        let turn = orient(side.start, corner, next.end);
        let is_back = turn == Orientation::Collinear && u.dot(v) < T::zero();
        // The sides moved meet at `reach` from their ends: the distance times the tangent of half
        // of the turn. Each formula is precise for half of the angles.
        let (cosine, sine) = (side.away.dot(next.away), cross(side.away, next.away).abs());
        let tangent = if cosine > T::zero() {
            sine / (T::one() + cosine)
        } else {
            (T::one() - cosine) / sine
        };
        let reach = tangent * self.distance.abs();
        let meeting = || {
            let ahead = if turn == Orientation::CounterClockwise {
                turned(u)
            } else {
                -turned(u)
            };
            Self::moved(corner, u + ahead * tangent)
        };
        let [from, to] = [u, v].map(|shift| Self::moved(corner, shift));
        if turn == outer || is_back {
            path.push(from);
            match self.style.join {
                Join::Round => self.add_arc(path, corner, side.away, next.away),
                Join::Miter { limit } => {
                    // Infinite for sides that come back.
                    if tangent.is_finite() && T::one().hypot(tangent) <= limit {
                        path.push(meeting());
                    }
                }
                Join::Bevel => {}
            }
            path.push(to);
        } else if turn == Orientation::Collinear {
            path.push(from);
        } else {
            // The rectangles of the two sides overlap. If the sides moved meet, what they have
            // in common is a kite, from the corner to this point. It is removed once. The
            // kites of the two ends of a side must be apart: a place in both of them would be
            // removed twice, but is only once too many times in the rectangles.
            if reach + reach <= side.length.min(next.length) {
                path.push(meeting());
            } else {
                path.extend([from, corner, to]);
            }
        }
    }

    /// Adds the points of an arc, without its ends: the shortest one between two directions,
    /// or half a turn on the outer side. Directions are unit vectors.
    fn add_arc(
        &self,
        path: &mut Vec<Point2<T>>,
        center: Point2<T>,
        u: Vector<T, 2>,
        v: Vector<T, 2>,
    ) {
        let is_outside = self.distance > T::zero();
        // Counterclockwise if the distance is positive.
        let [from, to] = if is_outside { [u, v] } else { [v, u] };
        let count = self.directions.len();
        let per_radian = T::from_f64(2.0 * f64::from(self.quarter)) / T::PI;
        let full_turn = T::PI + T::PI;
        let mut first = from.y().atan2(from.x());
        if first < T::zero() {
            first = first + full_turn;
        }
        // Half a turn may be negative, because of rounding.
        let angle = cross(from, to).atan2(from.dot(to)).abs();
        // At most `count` each. More directions than needed, since the next test is enough.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let [first, steps] = [first, angle].map(|x| (x * per_radian).to_f64() as usize);
        let start = path.len();
        let radius = self.distance.abs();
        let around = self.directions.iter().cycle().skip(first % count);
        path.extend(
            around
                .take((steps + 3).min(count))
                .filter(|w| cross(from, **w) > T::zero() && cross(**w, to) > T::zero())
                .map(|w| Self::moved(center, *w * radius)),
        );
        if !is_outside {
            path[start..].reverse();
        }
    }
}
