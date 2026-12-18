// SPDX-License-Identifier: MIT OR Apache-2.0
//! Exchange formats (WKT, WKB, GeoJSON, OBJ, STL, glTF) and ecosystem conversions.
//!
//! Layer: **Adapters**. Milestone(s): J3, J5, J7, J9. See `docs/PLAN.md`.
//!
//! Each format has its own feature. Available: `wkt`, `wkb`, `geojson`.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
#![no_std]

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;

mod error;
mod feature;
#[cfg(feature = "geojson")]
pub mod geojson;
#[cfg(any(feature = "geojson", feature = "wkb", feature = "wkt"))]
mod polygon;
#[cfg(feature = "wkb")]
pub mod wkb;
#[cfg(feature = "wkt")]
pub mod wkt;

pub use error::{Error, GeoJsonProblem, WkbProblem, WktProblem};
pub use feature::{Feature, Value};
