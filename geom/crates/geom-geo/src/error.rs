// SPDX-License-Identifier: MIT OR Apache-2.0
//! Error type of the crate (ADR-009).

use core::fmt;

/// Errors returned by `geom-geo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// There must be one Z or M coordinate per point.
    WrongCount {
        /// Number of points.
        expected: usize,
        /// Number of coordinates received.
        actual: usize,
    },
    /// A latitude must be between −90° and 90°, and other numbers finite.
    InvalidCoordinate,
    /// The radius must be between 1 m and 10⁹ m, and the flattening between 0 and 1/100.
    InvalidEllipsoid,
    /// The iterations do not lead to a result.
    NoConvergence,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongCount { expected, actual } => {
                write!(
                    f,
                    "{expected} Z or M coordinates are required, got {actual}"
                )
            }
            Self::InvalidCoordinate => {
                f.write_str("a latitude is beyond 90°, or a coordinate is not finite")
            }
            Self::InvalidEllipsoid => f.write_str("the ellipsoid is too large, small or flat"),
            Self::NoConvergence => f.write_str("the iterations do not converge"),
        }
    }
}

impl core::error::Error for Error {}
