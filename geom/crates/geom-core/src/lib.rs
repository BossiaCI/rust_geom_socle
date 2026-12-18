// SPDX-License-Identifier: MIT OR Apache-2.0
//! 2D, 3D and nD geometric primitives and shapes, bounding boxes and measurement traits.
//!
//! Layer: **Domain**. Milestone(s): J3, J8. See `docs/PLAN.md`.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
//!
//! Points, vectors and matrices come from `geom-linalg` and are re-exported here.
#![no_std]

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;

pub use geom_linalg::{
    Matrix, Matrix2, Matrix3, Matrix4, Point, Point2, Point3, Vector, Vector2, Vector3, Vector4,
};
