// SPDX-License-Identifier: MIT OR Apache-2.0
//! Error type of the crate (ADR-009).

use core::fmt;

/// Errors returned by `geom-algo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A coordinate is NaN or outside the domain of the exact predicates.
    OutsideDomain,
    /// The polygon is not valid: see [`Validate`](crate::Validate).
    InvalidPolygon,
    /// The result has more vertices than `u32` can count.
    TooManyPoints,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OutsideDomain => "a coordinate is NaN or outside the supported range",
            Self::InvalidPolygon => "the polygon is not valid",
            Self::TooManyPoints => "too many points",
        })
    }
}

impl core::error::Error for Error {}
