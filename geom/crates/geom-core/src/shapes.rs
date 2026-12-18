// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shapes defined by a few numbers: triangle, rectangle, circle, ellipse, arc.

use geom_linalg::{Point, Point2, UnitVector2, Vector2};
use geom_num::{Float, Real, Scalar};

use crate::{Aabb, Error};

/// Triangle. Its points may be aligned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Triangle<T, const N: usize = 2> {
    /// Corners, in any order.
    pub points: [Point<T, N>; 3],
}

impl<T, const N: usize> Triangle<T, N> {
    /// Triangle with these corners.
    pub const fn new(a: Point<T, N>, b: Point<T, N>, c: Point<T, N>) -> Self {
        Self { points: [a, b, c] }
    }
}

fn check_length<T: Real>(x: T) -> Result<T, Error> {
    if x >= T::zero() && x.is_finite() {
        Ok(x)
    } else {
        Err(Error::InvalidLength)
    }
}

/// Rectangle turned by any angle. For sides parallel to the axes, see [`Aabb`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rectangle<T> {
    center: Point2<T>,
    axis: UnitVector2<T>,
    half_size: Vector2<T>,
}

impl<T: Real> Rectangle<T> {
    /// Rectangle with a side of length `width` along `axis`, the other of length `height`.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidLength`] if a side is negative, infinite or NaN.
    pub fn new(
        center: Point2<T>,
        axis: UnitVector2<T>,
        width: T,
        height: T,
    ) -> Result<Self, Error> {
        let two = T::one() + T::one();
        let half_size = Vector2::new([check_length(width)? / two, check_length(height)? / two]);
        Ok(Self {
            center,
            axis,
            half_size,
        })
    }

    /// Center.
    #[must_use]
    pub fn center(&self) -> Point2<T> {
        self.center
    }

    /// Direction of the side measured by the width.
    #[must_use]
    pub fn axis(&self) -> UnitVector2<T> {
        self.axis
    }

    /// Width and height.
    #[must_use]
    pub fn size(&self) -> Vector2<T> {
        self.half_size + self.half_size
    }

    /// Corners, counterclockwise.
    #[must_use]
    pub fn corners(&self) -> [Point2<T>; 4] {
        let u = self.axis * self.half_size.x();
        let v = self.axis.into_vector().perp() * self.half_size.y();
        let c = self.center;
        [c - u - v, c + u - v, c + u + v, c - u + v]
    }

    /// Point in the frame of the rectangle: center at the origin, width along x.
    pub(crate) fn to_local(self, p: Point2<T>) -> Point2<T> {
        to_local(self.center, self.axis, p)
    }

    pub(crate) fn to_world(self, p: Point2<T>) -> Point2<T> {
        from_local(self.center, self.axis, p)
    }

    pub(crate) fn local_box(self) -> Aabb<T, 2> {
        let corner = Point::origin() + self.half_size;
        Aabb::from_corners(Point::origin() - self.half_size, corner)
    }
}

impl<T: Real> From<Aabb<T, 2>> for Rectangle<T> {
    fn from(b: Aabb<T, 2>) -> Self {
        let half_size = b.max() - b.center();
        let axis = UnitVector2::new_unchecked(Vector2::new([T::one(), T::zero()]));
        Self {
            center: b.center(),
            axis,
            half_size,
        }
    }
}

fn to_local<T: Scalar>(center: Point2<T>, axis: UnitVector2<T>, p: Point2<T>) -> Point2<T> {
    let v = p - center;
    Point::new([axis.dot(v), axis.into_vector().perp_dot(v)])
}

fn from_local<T: Scalar>(center: Point2<T>, axis: UnitVector2<T>, p: Point2<T>) -> Point2<T> {
    center + axis * p.x() + axis.into_vector().perp() * p.y()
}

/// Disk: the circle and its inside.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle<T> {
    center: Point2<T>,
    radius: T,
}

impl<T: Real> Circle<T> {
    /// Disk with this center and radius.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidLength`] if the radius is negative, infinite or NaN.
    pub fn new(center: Point2<T>, radius: T) -> Result<Self, Error> {
        Ok(Self {
            center,
            radius: check_length(radius)?,
        })
    }

    /// Center.
    #[must_use]
    pub fn center(&self) -> Point2<T> {
        self.center
    }

    /// Radius.
    #[must_use]
    pub fn radius(&self) -> T {
        self.radius
    }
}

/// Ellipse and its inside.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ellipse<T> {
    center: Point2<T>,
    axis: UnitVector2<T>,
    semi_axes: Vector2<T>,
}

impl<T: Real> Ellipse<T> {
    /// Ellipse with a half-length of `a` along `axis`, and of `b` across. Either may be the
    /// largest.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidLength`] if `a` or `b` is negative, infinite or NaN.
    pub fn new(center: Point2<T>, axis: UnitVector2<T>, a: T, b: T) -> Result<Self, Error> {
        let semi_axes = Vector2::new([check_length(a)?, check_length(b)?]);
        Ok(Self {
            center,
            axis,
            semi_axes,
        })
    }

    /// Center.
    #[must_use]
    pub fn center(&self) -> Point2<T> {
        self.center
    }

    /// Direction of the first semi-axis.
    #[must_use]
    pub fn axis(&self) -> UnitVector2<T> {
        self.axis
    }

    /// Half-lengths, along the axis and across.
    #[must_use]
    pub fn semi_axes(&self) -> Vector2<T> {
        self.semi_axes
    }

    pub(crate) fn to_local(self, p: Point2<T>) -> Point2<T> {
        to_local(self.center, self.axis, p)
    }

    pub(crate) fn to_world(self, p: Point2<T>) -> Point2<T> {
        from_local(self.center, self.axis, p)
    }
}

impl<T: Float> Ellipse<T> {
    /// Point of the outline for a parameter from 0 to 2π, counterclockwise. The parameter
    /// is an angle only for a circle.
    #[must_use]
    pub fn at(&self, parameter: T) -> Point2<T> {
        let (sin, cos) = parameter.sin_cos();
        self.to_world(Point::new([
            self.semi_axes.x() * cos,
            self.semi_axes.y() * sin,
        ]))
    }
}

/// Arc of a circle: a curve, without the inside.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arc<T> {
    center: Point2<T>,
    radius: T,
    start_angle: T,
    sweep: T,
}

impl<T: Float> Arc<T> {
    /// Arc from `start_angle`, turning by `sweep`: counterclockwise if positive, up to a
    /// full turn. Angles are in radians from the x axis.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidLength`] if the radius is negative, infinite or NaN;
    /// [`Error::InvalidAngle`] if an angle is infinite or NaN, or if `sweep` is beyond 2π.
    pub fn new(center: Point2<T>, radius: T, start_angle: T, sweep: T) -> Result<Self, Error> {
        let turn = T::PI + T::PI;
        if !(start_angle.is_finite() && sweep.abs() <= turn) {
            return Err(Error::InvalidAngle);
        }
        Ok(Self {
            center,
            radius: check_length(radius)?,
            start_angle,
            sweep,
        })
    }

    /// Center of the circle.
    #[must_use]
    pub fn center(&self) -> Point2<T> {
        self.center
    }

    /// Radius of the circle.
    #[must_use]
    pub fn radius(&self) -> T {
        self.radius
    }

    /// Angle of the first end.
    #[must_use]
    pub fn start_angle(&self) -> T {
        self.start_angle
    }

    /// Signed angle from the first end to the second one.
    #[must_use]
    pub fn sweep(&self) -> T {
        self.sweep
    }

    /// Point at a fraction `t` of the arc: the ends for 0 and 1.
    #[must_use]
    pub fn at(&self, t: T) -> Point2<T> {
        self.center + self.direction(t) * self.radius
    }

    /// Direction of a point of the arc from the center.
    pub(crate) fn direction(&self, t: T) -> Vector2<T> {
        let (sin, cos) = (self.reduced_start() + self.sweep * t).sin_cos();
        Vector2::new([cos, sin])
    }

    /// Start angle, without the many turns that would hide the sweep.
    fn reduced_start(&self) -> T {
        if self.start_angle.abs() <= T::from_f64(16.0) {
            return self.start_angle;
        }
        let (sin, cos) = self.start_angle.sin_cos();
        sin.atan2(cos)
    }

    /// Whether the arc crosses the half-line from the center at this angle.
    pub(crate) fn covers_angle(&self, angle: T) -> bool {
        let turn = T::PI + T::PI;
        let start = self.reduced_start();
        let from = if self.sweep < T::zero() {
            start + self.sweep
        } else {
            start
        };
        let offset = angle - from;
        offset - (offset / turn).floor() * turn <= self.sweep.abs()
    }
}
