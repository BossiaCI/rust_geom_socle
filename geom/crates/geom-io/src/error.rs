// SPDX-License-Identifier: MIT OR Apache-2.0
//! Error type of the crate (ADR-009).

use core::fmt;

/// Errors returned by `geom-io`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A WKT text cannot be read.
    Wkt {
        /// Position of the problem, in bytes from the start of the text.
        position: usize,
        /// What is wrong.
        problem: WktProblem,
    },
}

/// What is wrong in a WKT text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum WktProblem {
    /// Not the name of a supported geometry.
    UnknownGeometry,
    /// Z or M coordinates, not supported yet (ADR-005).
    UnsupportedDimension,
    /// An empty point, which `Point` cannot represent.
    EmptyPoint,
    /// A finite number is expected here.
    ExpectedNumber,
    /// This character is expected here.
    Expected(char),
    /// Text after the end of the geometry.
    TrailingText,
    /// Collections nested too deeply.
    TooDeep,
    /// The points do not form a line or a ring.
    InvalidGeometry(geom_core::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::Wkt { position, problem } = self;
        write!(f, "WKT, byte {position}: ")?;
        match problem {
            WktProblem::UnknownGeometry => f.write_str("unknown geometry type"),
            WktProblem::UnsupportedDimension => f.write_str("Z and M are not supported"),
            WktProblem::EmptyPoint => f.write_str("empty points are not supported"),
            WktProblem::ExpectedNumber => f.write_str("expected a finite number"),
            WktProblem::Expected(c) => write!(f, "expected '{c}'"),
            WktProblem::TrailingText => f.write_str("unexpected text after the geometry"),
            WktProblem::TooDeep => f.write_str("collections nested too deeply"),
            WktProblem::InvalidGeometry(error) => error.fmt(f),
        }
    }
}

impl core::error::Error for Error {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Wkt {
                problem: WktProblem::InvalidGeometry(error),
                ..
            } => Some(error),
            Self::Wkt { .. } => None,
        }
    }
}
