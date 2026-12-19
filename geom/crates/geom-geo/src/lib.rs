// SPDX-License-Identifier: MIT OR Apache-2.0
//! Geodesy: ellipsoids, datums, map projections, geodesic distances.
//!
//! Layer: **Adapters**. Milestone(s): J5, J7. See `docs/PLAN.md`.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
//!
//! Available: [`GeoGeometry`], a geometry with the altitudes and measures of its points
//! (ADR-005); [`Ellipsoid`]. With `std` or `libm`: [`Geodesic`], for precise distances,
//! azimuths and areas; [`haversine`] and [`vincenty`]; [`Datum`], to change the ellipsoid;
//! [`Projection`], for maps; [`Crs`], for both by EPSG code.
#![no_std]

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;

#[cfg(any(feature = "std", feature = "libm"))]
mod crs;
#[cfg(any(feature = "std", feature = "libm"))]
mod datum;
mod ellipsoid;
mod error;
#[cfg(any(feature = "std", feature = "libm"))]
mod geodesic;
mod geometry;
#[cfg(any(feature = "std", feature = "libm"))]
mod math;
#[cfg(any(feature = "std", feature = "libm"))]
mod projection;
#[cfg(any(feature = "std", feature = "libm"))]
mod sphere;

#[cfg(any(feature = "std", feature = "libm"))]
pub use crs::{Crs, DatumShift};
#[cfg(any(feature = "std", feature = "libm"))]
pub use datum::{Datum, Helmert, molodensky};
pub use ellipsoid::Ellipsoid;
pub use error::Error;
#[cfg(any(feature = "std", feature = "libm"))]
pub use geodesic::{Geodesic, GeodesicLine, GeodesicPath};
pub use geometry::{Dims, GeoCoord, GeoGeometry};
#[cfg(any(feature = "std", feature = "libm"))]
pub use projection::{Origin, Projection, utm_zone};
#[cfg(any(feature = "std", feature = "libm"))]
pub use sphere::{haversine, vincenty};
