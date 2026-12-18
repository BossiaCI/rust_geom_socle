// SPDX-License-Identifier: MIT OR Apache-2.0
//! Scalars, tolerances and exact geometric predicates (orientation, incircle).
//!
//! Layer: **Foundations**. Milestone(s): J1. See `docs/PLAN.md`.
//!
//! - [`Scalar`] ⊂ [`Real`] ⊂ [`Float`]: the number types algorithms are generic over. Each
//!   algorithm asks for the lowest level it needs (ADR-002).
//! - [`Tolerance`] and [`approx_eq`]: explicit tolerances, for constructions and for
//!   comparing results (ADR-006).
//! - [`predicates`]: [`orient2d`], [`orient3d`] and [`incircle`], whose answer is always
//!   exact, never subject to rounding.
//!
//! ```
//! use geom_num::{Orientation, orient2d};
//!
//! let turn = orient2d([0.0, 0.0], [1.0, 0.0], [1.0, 1.0]);
//! assert_eq!(turn, Some(Orientation::CounterClockwise));
//! assert_eq!(orient2d([0.0, 0.0], [1.0, 0.0], [f64::NAN, 1.0]), None);
//! ```
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004). Without either,
//! only [`Float`] has no implementation.
#![no_std]

#[cfg(feature = "std")]
extern crate std;

mod error;
mod expansion;
pub mod predicates;
mod scalar;
mod tolerance;

pub use error::Error;
pub use predicates::{
    CircleSide, ExactPredicates, Orientation, PlaneSide, Predicate, incircle, orient2d, orient3d,
};
pub use scalar::{Float, GeomFloat, Real, Scalar};
pub use tolerance::{Tolerance, approx_eq, ulps_eq};
