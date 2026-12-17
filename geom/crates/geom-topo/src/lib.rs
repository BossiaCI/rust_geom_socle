// SPDX-License-Identifier: MIT OR Apache-2.0
//! Topological structures: planar graph, half-edge (DCEL), meshes, B-Rep.
//!
//! Layer: **Domain**. Milestone(s): J6, J9. See `docs/PLAN.md`.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
#![no_std]

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;
