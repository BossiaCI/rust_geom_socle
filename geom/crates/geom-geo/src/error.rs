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
        }
    }
}

impl core::error::Error for Error {}
