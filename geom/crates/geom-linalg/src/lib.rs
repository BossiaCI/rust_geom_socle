// SPDX-License-Identifier: MIT OR Apache-2.0
//! Vectors, matrices, quaternions, affine and projective transforms in N dimensions.
//!
//! Layer: **Foundations**. Milestone(s): J2. See `docs/PLAN.md`.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
#![no_std]

#[cfg(feature = "std")]
extern crate std;
