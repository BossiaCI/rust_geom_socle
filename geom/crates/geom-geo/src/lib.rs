// SPDX-License-Identifier: MIT OR Apache-2.0
//! Geodesy: ellipsoids, datums, map projections, geodesic distances.
//!
//! Layer: **Adapters**. Milestone(s): J5, J7. See `docs/PLAN.md`.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
//!
//! Available: [`GeoGeometry`], a geometry with the altitudes and measures of its points
//! (ADR-005).
#![no_std]

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;

mod error;
mod geometry;

pub use error::Error;
pub use geometry::{Dims, GeoCoord, GeoGeometry};
