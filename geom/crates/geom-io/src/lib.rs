// SPDX-License-Identifier: MIT OR Apache-2.0
//! Exchange formats (WKT, WKB, GeoJSON, OBJ, STL, glTF) and ecosystem conversions.
//!
//! Layer: **Adapters**. Milestone(s): J3, J5, J7, J9. See `docs/PLAN.md`.
//!
//! Each format has its own feature. Available: `wkt`.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
#![no_std]

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;

mod error;
#[cfg(feature = "wkt")]
pub mod wkt;

pub use error::{Error, WktProblem};
