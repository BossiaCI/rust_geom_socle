// SPDX-License-Identifier: MIT OR Apache-2.0
//! Well-known text (OGC 06-103r4, §7), in 2D.
//!
//! ```
//! use geom_io::wkt;
//!
//! let geometry = wkt::read::<f64>("POLYGON ((0 0, 4 0, 4 3, 0 0))")?;
//! assert_eq!(wkt::write(&geometry), "POLYGON ((0 0, 4 0, 4 3, 0 0))");
//! # Ok::<(), geom_io::Error>(())
//! ```
//!
//! Not supported yet: Z and M coordinates (ADR-005), curves, and the `SRID=` prefix of
//! PostGIS. `POINT EMPTY` is refused, since `Point` always has coordinates.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::{self, Display, Write};
use core::str::FromStr;

use geom_core::num::Real;
use geom_core::{
    Geometry, GeometryCollection, LineString, LinearRing, MultiLineString, MultiPoint,
    MultiPolygon, Point2, Polygon,
};

use crate::{Error, WktProblem};

/// Deepest nesting of collections accepted: an untrusted text must not overflow the stack.
const MAX_DEPTH: usize = 32;

/// Reads a geometry.
///
/// Letter case and extra spaces do not matter. The points of a `MULTIPOINT` may be without
/// their own parentheses. Coordinates are rounded to the nearest `T`.
///
/// # Errors
///
/// [`Error::Wkt`], with the position of the problem.
pub fn read<T: Real + FromStr>(text: &str) -> Result<Geometry<T>, Error> {
    let mut reader = Reader { text, position: 0 };
    let geometry = reader.geometry(0)?;
    reader.skip_spaces();
    if reader.position < text.len() {
        return Err(reader.error(WktProblem::TrailingText));
    }
    Ok(geometry)
}

struct Reader<'a> {
    text: &'a str,
    /// Always at the start of a character.
    position: usize,
}

impl<'a> Reader<'a> {
    fn error(&self, problem: WktProblem) -> Error {
        Error::Wkt {
            position: self.position,
            problem,
        }
    }

    fn rest(&self) -> &'a str {
        self.text.get(self.position..).unwrap_or_default()
    }

    fn skip_spaces(&mut self) {
        let rest = self.rest();
        self.position += rest.len() - rest.trim_start().len();
    }

    /// Next characters that satisfy the condition, without moving.
    fn peek(&mut self, accept: impl Fn(char) -> bool) -> &'a str {
        self.skip_spaces();
        let rest = self.rest();
        let end = rest.find(|c| !accept(c)).unwrap_or(rest.len());
        rest.get(..end).unwrap_or_default()
    }

    fn peek_word(&mut self) -> &'a str {
        self.peek(|c| c.is_ascii_alphabetic())
    }

    fn accept(&mut self, c: char) -> bool {
        self.skip_spaces();
        let found = self.rest().starts_with(c);
        if found {
            self.position += c.len_utf8();
        }
        found
    }

    fn expect(&mut self, c: char) -> Result<(), Error> {
        if self.accept(c) {
            Ok(())
        } else {
            Err(self.error(WktProblem::Expected(c)))
        }
    }

    fn accept_empty(&mut self) -> bool {
        let word = self.peek_word();
        let found = word.eq_ignore_ascii_case("EMPTY");
        if found {
            self.position += word.len();
        }
        found
    }

    /// `EMPTY`, or items between parentheses.
    fn list<I>(
        &mut self,
        mut item: impl FnMut(&mut Self) -> Result<I, Error>,
    ) -> Result<Vec<I>, Error> {
        let mut items = Vec::new();
        if self.accept_empty() {
            return Ok(items);
        }
        self.expect('(')?;
        loop {
            items.push(item(self)?);
            if !self.accept(',') {
                self.expect(')')?;
                return Ok(items);
            }
        }
    }

    fn number<T: Real + FromStr>(&mut self) -> Result<T, Error> {
        let text = self.peek(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-'));
        match text.parse::<T>() {
            // Rust also reads "inf", "nan", and numbers too large for T.
            Ok(x) if x.is_finite() => {
                self.position += text.len();
                Ok(x)
            }
            _ => Err(self.error(WktProblem::ExpectedNumber)),
        }
    }

    fn point<T: Real + FromStr>(&mut self) -> Result<Point2<T>, Error> {
        let point = Point2::new([self.number()?, self.number()?]);
        let next = self.peek(|c| !matches!(c, ',' | ')'));
        if next.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | '+' | '-')) {
            return Err(self.error(WktProblem::UnsupportedDimension));
        }
        Ok(point)
    }

    /// Point between parentheses.
    fn single_point<T: Real + FromStr>(&mut self) -> Result<Point2<T>, Error> {
        self.skip_spaces();
        let start = self.position;
        if self.accept_empty() {
            return Err(Error::Wkt {
                position: start,
                problem: WktProblem::EmptyPoint,
            });
        }
        self.expect('(')?;
        let point = self.point()?;
        self.expect(')')?;
        Ok(point)
    }

    /// Builds a geometry from points. An error is reported at the start of the points.
    fn build_from_points<T: Real + FromStr, G>(
        &mut self,
        build: impl FnOnce(Vec<Point2<T>>) -> Result<G, geom_core::Error>,
    ) -> Result<G, Error> {
        self.skip_spaces();
        let position = self.position;
        let points = self.list(Self::point)?;
        build(points).map_err(|e| Error::Wkt {
            position,
            problem: WktProblem::InvalidGeometry(e),
        })
    }

    fn line_string<T: Real + FromStr>(&mut self) -> Result<LineString<T>, Error> {
        self.build_from_points(LineString::new)
    }

    /// Empty rings are skipped, except an empty outer ring around holes.
    fn polygon<T: Real + FromStr>(&mut self) -> Result<Polygon<T>, Error> {
        self.skip_spaces();
        let position = self.position;
        let rings = self.list(|r| {
            let start = r.position;
            if r.accept_empty() {
                return Ok(None);
            }
            r.position = start;
            r.build_from_points(LinearRing::new).map(Some)
        })?;
        let is_hollow = rings.first().is_some_and(Option::is_none);
        let mut rings = rings.into_iter().flatten();
        match rings.next() {
            None => Ok(Polygon::empty()),
            Some(_) if is_hollow => {
                let error = geom_core::Error::TooFewPoints {
                    required: 4,
                    actual: 0,
                };
                Err(Error::Wkt {
                    position,
                    problem: WktProblem::InvalidGeometry(error),
                })
            }
            Some(exterior) => Ok(Polygon::new(exterior, rings.collect())),
        }
    }

    fn geometry<T: Real + FromStr>(&mut self, depth: usize) -> Result<Geometry<T>, Error> {
        if depth > MAX_DEPTH {
            return Err(self.error(WktProblem::TooDeep));
        }
        let name = self.peek_word();
        let start = self.position;
        self.position += name.len();
        let dimension = self.peek_word();
        if ["Z", "M", "ZM"]
            .iter()
            .any(|d| dimension.eq_ignore_ascii_case(d))
        {
            return Err(self.error(WktProblem::UnsupportedDimension));
        }
        let is = |expected: &str| name.eq_ignore_ascii_case(expected);
        Ok(if is("POINT") {
            self.single_point()?.into()
        } else if is("LINESTRING") {
            self.line_string()?.into()
        } else if is("POLYGON") {
            self.polygon()?.into()
        } else if is("MULTIPOINT") {
            MultiPoint(self.list(|r| {
                r.skip_spaces();
                if r.rest().starts_with('(') || r.peek_word().eq_ignore_ascii_case("EMPTY") {
                    r.single_point()
                } else {
                    r.point()
                }
            })?)
            .into()
        } else if is("MULTILINESTRING") {
            MultiLineString(self.list(Self::line_string)?).into()
        } else if is("MULTIPOLYGON") {
            MultiPolygon(self.list(Self::polygon)?).into()
        } else if is("GEOMETRYCOLLECTION") {
            GeometryCollection(self.list(|r| r.geometry(depth + 1))?).into()
        } else {
            return Err(Error::Wkt {
                position: start,
                problem: WktProblem::UnknownGeometry,
            });
        })
    }
}

/// Text of a geometry. Reading it back gives exactly the same coordinates.
///
/// [`read`] refuses collections nested more than 32 times in each other.
///
/// Infinite and NaN coordinates are written as such, but no reader accepts them.
#[must_use]
pub fn write<T: Real + Display>(geometry: &Geometry<T>) -> String {
    let mut text = String::new();
    // Writing to a `String` never fails.
    let _ = write_geometry(&mut text, geometry);
    text
}

fn write_geometry<T: Real + Display>(out: &mut String, geometry: &Geometry<T>) -> fmt::Result {
    match geometry {
        Geometry::Point(g) => {
            out.write_str("POINT ")?;
            write_list(out, &[*g], write_point)
        }
        Geometry::LineString(g) => {
            out.write_str("LINESTRING ")?;
            write_list(out, g.points(), write_point)
        }
        Geometry::Polygon(g) => {
            out.write_str("POLYGON ")?;
            write_polygon(out, g)
        }
        Geometry::MultiPoint(g) => {
            out.write_str("MULTIPOINT ")?;
            write_list(out, &g.0, |out, p| write_list(out, &[*p], write_point))
        }
        Geometry::MultiLineString(g) => {
            out.write_str("MULTILINESTRING ")?;
            write_list(out, &g.0, |out, line| {
                write_list(out, line.points(), write_point)
            })
        }
        Geometry::MultiPolygon(g) => {
            out.write_str("MULTIPOLYGON ")?;
            write_list(out, &g.0, write_polygon)
        }
        Geometry::GeometryCollection(g) => {
            out.write_str("GEOMETRYCOLLECTION ")?;
            write_list(out, &g.0, write_geometry)
        }
        // `Geometry` is non-exhaustive: a variant added there must be added here.
        _ => Err(fmt::Error),
    }
}

fn write_polygon<T: Real + Display>(out: &mut String, polygon: &Polygon<T>) -> fmt::Result {
    write_list(out, polygon.rings(), |out, ring| {
        write_list(out, ring.points(), write_point)
    })
}

fn write_point<T: Display + Copy>(out: &mut String, p: &Point2<T>) -> fmt::Result {
    let [x, y] = p.as_array();
    write!(out, "{x} {y}")
}

fn write_list<I>(
    out: &mut String,
    items: &[I],
    mut write_item: impl FnMut(&mut String, &I) -> fmt::Result,
) -> fmt::Result {
    if items.is_empty() {
        return out.write_str("EMPTY");
    }
    for (i, item) in items.iter().enumerate() {
        out.write_str(if i == 0 { "(" } else { ", " })?;
        write_item(out, item)?;
    }
    out.write_str(")")
}
