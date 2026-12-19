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
    /// The scale of a [`PrecisionModel`](crate::PrecisionModel) cannot be used.
    InvalidScale,
    /// Rounding always creates new crossings.
    TooManyPasses,
    /// A collection has lines and polygons.
    MixedCollection,
    /// An edge refers to a point that does not exist.
    InvalidIndex,
    /// Two imposed edges cross.
    CrossingEdges,
    /// The distance of a buffer is infinite or NaN.
    InvalidDistance,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OutsideDomain => "a coordinate is NaN or outside the supported range",
            Self::InvalidPolygon => "the polygon is not valid",
            Self::TooManyPoints => "too many points",
            Self::InvalidScale => "the scale of the grid is not a usable positive number",
            Self::TooManyPasses => "rounding always creates new crossings",
            Self::MixedCollection => "a collection has lines and polygons",
            Self::InvalidIndex => "an edge refers to a point that does not exist",
            Self::CrossingEdges => "two edges cross",
            Self::InvalidDistance => "the distance is not a finite number",
        })
    }
}

impl core::error::Error for Error {}
