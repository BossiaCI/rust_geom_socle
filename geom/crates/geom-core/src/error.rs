// SPDX-License-Identifier: MIT OR Apache-2.0
//! Error type of the crate (ADR-009).

use core::fmt;

/// Errors returned by the constructors of `geom-core`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A line or a ring has too few points.
    TooFewPoints {
        /// Smallest number accepted.
        required: usize,
        /// Number received.
        actual: usize,
    },
    /// The last point of a ring is not equal to the first one.
    RingNotClosed,
    /// A radius or a side is negative, infinite or NaN.
    InvalidLength,
    /// An angle is infinite, NaN, or beyond a full turn.
    InvalidAngle,
    /// A triangle refers to a vertex that does not exist.
    InvalidIndex {
        /// Position of the vertex.
        index: u32,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooFewPoints { required, actual } => {
                write!(f, "at least {required} points are required, got {actual}")
            }
            Self::RingNotClosed => f.write_str("the last point of a ring must equal the first one"),
            Self::InvalidLength => f.write_str("a length must be finite and not negative"),
            Self::InvalidAngle => f.write_str("an angle must be finite and at most a full turn"),
            Self::InvalidIndex { index } => write!(f, "vertex {index} does not exist"),
        }
    }
}

impl core::error::Error for Error {}
