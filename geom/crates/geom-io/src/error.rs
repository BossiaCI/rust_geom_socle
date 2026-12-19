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
    /// Bytes are not valid WKB, or a geometry cannot be written as WKB.
    Wkb {
        /// Position of the problem, in bytes from the start.
        position: usize,
        /// What is wrong.
        problem: WkbProblem,
    },
    /// A GeoJSON text cannot be read, or features cannot be written as GeoJSON.
    GeoJson {
        /// Position of the feature in the collection, from 0.
        feature: usize,
        /// What is wrong.
        problem: GeoJsonProblem,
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

/// What is wrong in WKB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum WkbProblem {
    /// The bytes stop before the end of the geometry.
    UnexpectedEnd,
    /// The byte order is neither 0 nor 1.
    InvalidByteOrder,
    /// Not the code of a supported geometry, or not the one expected in a collection.
    UnexpectedType(u32),
    /// Parts of a collection do not all have Z, or do not all have M.
    MixedDimensions,
    /// An empty point, which `Point` cannot represent.
    EmptyPoint,
    /// An X or Y coordinate is infinite or NaN.
    NotFinite,
    /// Bytes after the end of the geometry.
    TrailingBytes,
    /// Collections nested too deeply.
    TooDeep,
    /// The points do not form a line or a ring.
    InvalidGeometry(geom_core::Error),
    /// The geometry cannot be written: more than 2³² − 1 parts.
    TooLarge,
    /// The geometry cannot be written: its type has no WKB code here.
    UnsupportedGeometry,
}

/// What is wrong in GeoJSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum GeoJsonProblem {
    /// Not valid JSON. Lines and columns start at 1.
    Syntax {
        /// Line of the text.
        line: usize,
        /// Column of the line, in bytes.
        column: usize,
    },
    /// The `type` is missing, unknown, or not the one expected here.
    UnexpectedType,
    /// This member is missing or has the wrong type.
    InvalidMember(&'static str),
    /// A position must be a list of two numbers or more.
    InvalidPosition,
    /// An empty point, which `Point` cannot represent.
    EmptyPoint,
    /// The points do not form a line or a ring.
    InvalidGeometry(geom_core::Error),
    /// GeoJSON has no numbers for infinite and NaN coordinates.
    NotFinite,
    /// GeoJSON has no M coordinates: remove them first.
    UnsupportedMeasure,
    /// The geometry cannot be written: its type does not exist in GeoJSON.
    UnsupportedGeometry,
    /// Attributes or collections nested too deeply.
    TooDeep,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wkt { position, problem } => write!(f, "WKT, byte {position}: {problem}"),
            Self::Wkb { position, problem } => write!(f, "WKB, byte {position}: {problem}"),
            Self::GeoJson { feature, problem } => {
                write!(f, "GeoJSON, feature {feature}: {problem}")
            }
        }
    }
}

impl fmt::Display for WktProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownGeometry => f.write_str("unknown geometry type"),
            Self::UnsupportedDimension => f.write_str("Z and M are not supported"),
            Self::EmptyPoint => f.write_str("empty points are not supported"),
            Self::ExpectedNumber => f.write_str("expected a finite number"),
            Self::Expected(c) => write!(f, "expected '{c}'"),
            Self::TrailingText => f.write_str("unexpected text after the geometry"),
            Self::TooDeep => f.write_str("collections nested too deeply"),
            Self::InvalidGeometry(error) => error.fmt(f),
        }
    }
}

impl fmt::Display for WkbProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEnd => f.write_str("unexpected end"),
            Self::InvalidByteOrder => f.write_str("the byte order must be 0 or 1"),
            Self::UnexpectedType(code) => write!(f, "unexpected geometry type {code}"),
            Self::MixedDimensions => f.write_str("the parts do not have the same coordinates"),
            Self::EmptyPoint => f.write_str("empty points are not supported"),
            Self::NotFinite => f.write_str("infinite or NaN coordinate"),
            Self::TrailingBytes => f.write_str("unexpected bytes after the geometry"),
            Self::TooDeep => f.write_str("collections nested too deeply"),
            Self::InvalidGeometry(error) => error.fmt(f),
            Self::TooLarge => f.write_str("too many parts"),
            Self::UnsupportedGeometry => f.write_str("unsupported geometry type"),
        }
    }
}

impl fmt::Display for GeoJsonProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { line, column } => {
                write!(f, "invalid JSON at line {line}, column {column}")
            }
            Self::UnexpectedType => f.write_str("missing or unexpected \"type\""),
            Self::InvalidMember(name) => write!(f, "missing or invalid \"{name}\""),
            Self::InvalidPosition => f.write_str("a position must have two numbers or more"),
            Self::EmptyPoint => f.write_str("empty points are not supported"),
            Self::InvalidGeometry(error) => error.fmt(f),
            Self::NotFinite => f.write_str("infinite or NaN coordinate"),
            Self::UnsupportedMeasure => f.write_str("M coordinates are not supported"),
            Self::UnsupportedGeometry => f.write_str("unsupported geometry type"),
            Self::TooDeep => f.write_str("attributes or collections nested too deeply"),
        }
    }
}

impl core::error::Error for Error {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Wkt {
                problem: WktProblem::InvalidGeometry(error),
                ..
            }
            | Self::Wkb {
                problem: WkbProblem::InvalidGeometry(error),
                ..
            }
            | Self::GeoJson {
                problem: GeoJsonProblem::InvalidGeometry(error),
                ..
            } => Some(error),
            _ => None,
        }
    }
}
