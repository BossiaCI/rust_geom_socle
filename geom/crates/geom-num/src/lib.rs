// SPDX-License-Identifier: MIT OR Apache-2.0
//! Scalars, tolerances and exact geometric predicates (orientation, incircle).
//!
//! Layer: **Foundations**. Milestone(s): J1. See `docs/PLAN.md`.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
#![no_std]

#[cfg(feature = "std")]
extern crate std;
