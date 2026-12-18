// SPDX-License-Identifier: MIT OR Apache-2.0
//! Vectors, matrices, quaternions, affine and projective transforms in N dimensions.
//!
//! Layer: **Foundations**. Milestone(s): J2. See `docs/PLAN.md`.
//!
//! - [`Point`] and [`Vector`] are distinct types: the difference of two points is a vector,
//!   and points cannot be added. The dimension is part of the type (ADR-003).
//! - [`Matrix`] with its decompositions: [`Lu`], [`Qr`], [`Svd`], [`SymmetricEigen`].
//! - [`UnitQuaternion`] for 3D rotations.
//! - [`Affine`] and [`Projective`] transforms. `(f * g)` applies `g` first.
//!
//! Vectors are columns: a matrix applies on the left, `m * v`. Angles are in radians.
//!
//! ```
//! use geom_linalg::{Affine, Point, Vector};
//!
//! let quarter_turn = Affine::rotation(core::f64::consts::FRAC_PI_2);
//! let shift = Affine::from_translation(Vector::new([10.0, 0.0]));
//! let p = (shift * quarter_turn).apply_point(Point::new([1.0, 0.0]));
//! assert!(p.distance(Point::new([10.0, 1.0])) < 1e-12);
//! ```
//!
//! With the `mint` feature, points, vectors and matrices convert from and to those of the
//! [`mint`](https://docs.rs/mint) crate, and through it, of most mathematical crates
//! (ADR-011).
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004). Without either,
//! whatever needs a square root or trigonometry is not available.
#![no_std]

#[cfg(feature = "std")]
extern crate std;

mod decomposition;
mod matrix;
#[cfg(feature = "mint")]
mod mint_conversions;
mod point;
mod quaternion;
mod transform;
mod vector;

#[cfg(feature = "mint")]
pub use mint;

pub use decomposition::{Lu, Qr, Svd, SymmetricEigen};
pub use matrix::{Matrix, Matrix2, Matrix3, Matrix4};
pub use point::{Point, Point2, Point3};
pub use quaternion::{Quaternion, UnitQuaternion};
pub use transform::{Affine, Affine2, Affine3, Projective, Projective2, Projective3, Transform};
pub use vector::{
    Normal3, UnitVector, UnitVector2, UnitVector3, Vector, Vector2, Vector3, Vector4,
};
