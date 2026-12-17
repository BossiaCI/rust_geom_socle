// SPDX-License-Identifier: MIT OR Apache-2.0
//! Geodesy: ellipsoids, datums, map projections, geodesic distances.
//!
//! Layer: **Adapters**. Milestone(s): J7. See `docs/PLAN.md`.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
#![no_std]

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;
