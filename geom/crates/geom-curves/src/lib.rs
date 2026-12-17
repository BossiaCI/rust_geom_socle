// SPDX-License-Identifier: MIT OR Apache-2.0
//! Curves and surfaces: Bezier, B-splines, NURBS, tessellation.
//!
//! Layer: **Algorithms**. Milestone(s): J10. See `docs/PLAN.md`.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
#![no_std]

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;
