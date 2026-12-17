// SPDX-License-Identifier: MIT OR Apache-2.0
//! 2D, 3D and nD geometric primitives and shapes, bounding boxes and measurement traits.
//!
//! Layer: **Domain**. Milestone(s): J3, J8. See `docs/PLAN.md`.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
#![no_std]

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;
