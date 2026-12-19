// SPDX-License-Identifier: MIT OR Apache-2.0
//! Error type of the crate (ADR-009).

use core::fmt;

/// Errors returned by `geom-topo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A coordinate is NaN or outside the domain of the exact predicates.
    OutsideDomain,
    /// An edge starts and ends at the same point.
    EmptyEdge,
    /// Two edges leave a point in the same direction.
    OverlappingEdges,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OutsideDomain => "a coordinate is NaN or outside the supported range",
            Self::EmptyEdge => "an edge starts and ends at the same point",
            Self::OverlappingEdges => "two edges overlap",
        })
    }
}

impl core::error::Error for Error {}
