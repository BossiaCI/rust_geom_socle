// SPDX-License-Identifier: MIT OR Apache-2.0
//! Well-known binary (OGC 06-103r4, §8), with Z and M, and its PostGIS variant EWKB.
//!
//! ```
//! use geom_core::{Geometry, Point};
//! use geom_io::wkb;
//!
//! let point = Geometry::from(Point::new([2.35, 48.85])).into();
//! let bytes = wkb::write_ewkb(&point, Some(4326), wkb::ByteOrder::LittleEndian)?;
//! let (geometry, srid) = wkb::read(&bytes)?;
//! assert_eq!((geometry, srid), (point, Some(4326)));
//! # Ok::<(), geom_io::Error>(())
//! ```
//!
//! Empty points are refused, since `Point` always has coordinates. Curves are not supported.

use alloc::vec::Vec;

use geom_core::{
    Geometry, GeometryCollection, LineString, LinearRing, MultiLineString, MultiPoint,
    MultiPolygon, Point2, Polygon,
};
use geom_geo::{Dims, GeoGeometry};

use crate::{Error, WkbProblem, polygon};

/// Deepest nesting of collections accepted: untrusted bytes must not overflow the stack.
const MAX_DEPTH: usize = 32;

const POINT: u32 = 1;
const LINE_STRING: u32 = 2;
const POLYGON: u32 = 3;
const MULTI_POINT: u32 = 4;
const MULTI_LINE_STRING: u32 = 5;
const MULTI_POLYGON: u32 = 6;
const GEOMETRY_COLLECTION: u32 = 7;

// Flags of EWKB. ISO WKB adds 1000 to the type for Z, and 2000 for M.
const EWKB_Z: u32 = 0x8000_0000;
const EWKB_M: u32 = 0x4000_0000;
const EWKB_SRID: u32 = 0x2000_0000;

/// Order of the bytes of each number. Readers accept both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(missing_docs)] // Usual names.
pub enum ByteOrder {
    BigEndian,
    /// The usual choice.
    #[default]
    LittleEndian,
}

/// Reads a geometry, in ISO WKB or EWKB, and its reference system if it has one.
///
/// The number of the reference system, or SRID, is most often an EPSG code. Those of the
/// parts of a collection are ignored. Z and M may be NaN, X and Y may not.
///
/// # Errors
///
/// [`Error::Wkb`], with the position of the problem.
pub fn read(bytes: &[u8]) -> Result<(GeoGeometry<f64>, Option<u32>), Error> {
    let mut reader = Reader {
        bytes,
        position: 0,
        order: ByteOrder::default(),
        dims: None,
        srid: None,
        z: Vec::new(),
        m: Vec::new(),
    };
    let planar = reader.geometry(0)?;
    if reader.position < bytes.len() {
        return Err(error(reader.position, WkbProblem::TrailingBytes));
    }
    let dims = reader.dims.unwrap_or(Dims::Xy);
    let z = dims.has_z().then_some(reader.z);
    let m = dims.has_m().then_some(reader.m);
    // The reader adds one Z and one M per point: this cannot fail.
    let geometry = GeoGeometry::new(planar, z, m)
        .map_err(|_| error(reader.position, WkbProblem::MixedDimensions))?;
    Ok((geometry, reader.srid))
}

const fn error(position: usize, problem: WkbProblem) -> Error {
    Error::Wkb { position, problem }
}

struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
    /// Of the part being read.
    order: ByteOrder,
    /// The same for all parts.
    dims: Option<Dims>,
    srid: Option<u32>,
    z: Vec<f64>,
    m: Vec<f64>,
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let rest = self.bytes.get(self.position..).unwrap_or_default();
        let Some(bytes) = rest.first_chunk() else {
            return Err(error(self.position, WkbProblem::UnexpectedEnd));
        };
        self.position += N;
        Ok(*bytes)
    }

    fn integer(&mut self) -> Result<u32, Error> {
        let bytes = self.take()?;
        Ok(match self.order {
            ByteOrder::BigEndian => u32::from_be_bytes(bytes),
            ByteOrder::LittleEndian => u32::from_le_bytes(bytes),
        })
    }

    fn number(&mut self) -> Result<f64, Error> {
        let bytes = self.take()?;
        Ok(match self.order {
            ByteOrder::BigEndian => f64::from_be_bytes(bytes),
            ByteOrder::LittleEndian => f64::from_le_bytes(bytes),
        })
    }

    /// A count, then this number of items. Each item has at least 4 bytes, so a false count
    /// soon reaches the end of the bytes.
    fn list<I>(
        &mut self,
        mut item: impl FnMut(&mut Self) -> Result<I, Error>,
    ) -> Result<Vec<I>, Error> {
        let count = self.integer()?;
        let mut items = Vec::new();
        for _ in 0..count {
            items.push(item(self)?);
        }
        Ok(items)
    }

    fn point(&mut self) -> Result<Point2<f64>, Error> {
        let start = self.position;
        let (x, y) = (self.number()?, self.number()?);
        if x.is_nan() && y.is_nan() {
            return Err(error(start, WkbProblem::EmptyPoint));
        }
        if !(x.is_finite() && y.is_finite()) {
            return Err(error(start, WkbProblem::NotFinite));
        }
        let dims = self.dims.unwrap_or(Dims::Xy);
        if dims.has_z() {
            let z = self.number()?;
            self.z.push(z);
        }
        if dims.has_m() {
            let m = self.number()?;
            self.m.push(m);
        }
        Ok(Point2::new([x, y]))
    }

    fn line_string(&mut self) -> Result<LineString<f64>, Error> {
        let start = self.position;
        let points = self.list(Self::point)?;
        LineString::new(points).map_err(|e| error(start, WkbProblem::InvalidGeometry(e)))
    }

    fn polygon(&mut self) -> Result<Polygon<f64>, Error> {
        let start = self.position;
        let rings = self.list(|r| {
            let start = r.position;
            let points = r.list(Self::point)?;
            if points.is_empty() {
                return Ok(None);
            }
            let ring = LinearRing::new(points);
            ring.map(Some)
                .map_err(|e| error(start, WkbProblem::InvalidGeometry(e)))
        })?;
        polygon::from_rings(rings).map_err(|e| error(start, WkbProblem::InvalidGeometry(e)))
    }

    /// Byte order and type. Returns the type without Z and M.
    fn header(&mut self) -> Result<u32, Error> {
        let start = self.position;
        let [order] = self.take()?;
        self.order = match order {
            0 => ByteOrder::BigEndian,
            1 => ByteOrder::LittleEndian,
            _ => return Err(error(start, WkbProblem::InvalidByteOrder)),
        };
        let code = self.integer()?;
        let iso = code & !(EWKB_Z | EWKB_M | EWKB_SRID);
        let (kind, thousands) = (iso % 1000, iso / 1000);
        if thousands > 3 {
            return Err(error(start + 1, WkbProblem::UnexpectedType(code)));
        }
        let has_z = code & EWKB_Z != 0 || thousands & 1 != 0;
        let has_m = code & EWKB_M != 0 || thousands & 2 != 0;
        let dims = Dims::new(has_z, has_m);
        if *self.dims.get_or_insert(dims) != dims {
            return Err(error(start + 1, WkbProblem::MixedDimensions));
        }
        if code & EWKB_SRID != 0 {
            let srid = self.integer()?;
            if start == 0 {
                self.srid = Some(srid);
            }
        }
        Ok(kind)
    }

    /// Parts that have their own header, all of the same type.
    fn parts<I>(
        &mut self,
        kind: u32,
        mut part: impl FnMut(&mut Self) -> Result<I, Error>,
    ) -> Result<Vec<I>, Error> {
        let order = self.order;
        self.list(|r| {
            let start = r.position;
            let actual = r.header()?;
            if actual != kind {
                return Err(error(start + 1, WkbProblem::UnexpectedType(actual)));
            }
            let part = part(r)?;
            r.order = order;
            Ok(part)
        })
    }

    fn geometry(&mut self, depth: usize) -> Result<Geometry<f64>, Error> {
        let start = self.position;
        if depth > MAX_DEPTH {
            return Err(error(start, WkbProblem::TooDeep));
        }
        Ok(match self.header()? {
            POINT => self.point()?.into(),
            LINE_STRING => self.line_string()?.into(),
            POLYGON => self.polygon()?.into(),
            MULTI_POINT => MultiPoint(self.parts(POINT, Self::point)?).into(),
            MULTI_LINE_STRING => {
                MultiLineString(self.parts(LINE_STRING, Self::line_string)?).into()
            }
            MULTI_POLYGON => MultiPolygon(self.parts(POLYGON, Self::polygon)?).into(),
            GEOMETRY_COLLECTION => {
                let order = self.order;
                let parts = self.list(|r| {
                    let part = r.geometry(depth + 1)?;
                    r.order = order;
                    Ok(part)
                })?;
                GeometryCollection(parts).into()
            }
            kind => return Err(error(start + 1, WkbProblem::UnexpectedType(kind))),
        })
    }
}

/// ISO WKB of a geometry. Reading it back gives exactly the same coordinates.
///
/// Infinite and NaN coordinates are written as such, but [`read`] refuses them in X and Y.
///
/// # Errors
///
/// [`Error::Wkb`] if a part has more than 2³² − 1 parts or points.
pub fn write(geometry: &GeoGeometry<f64>, order: ByteOrder) -> Result<Vec<u8>, Error> {
    let dims = geometry.dims();
    let code = if dims.has_z() { 1000 } else { 0 } + if dims.has_m() { 2000 } else { 0 };
    let mut writer = Writer::new(geometry, order, code);
    writer.geometry(geometry.planar(), None)?;
    Ok(writer.bytes)
}

/// EWKB of a geometry, for PostGIS, with the number of its reference system.
///
/// # Errors
///
/// Same as [`write()`].
pub fn write_ewkb(
    geometry: &GeoGeometry<f64>,
    srid: Option<u32>,
    order: ByteOrder,
) -> Result<Vec<u8>, Error> {
    let dims = geometry.dims();
    let code = if dims.has_z() { EWKB_Z } else { 0 } | if dims.has_m() { EWKB_M } else { 0 };
    let mut writer = Writer::new(geometry, order, code);
    writer.geometry(geometry.planar(), srid)?;
    Ok(writer.bytes)
}

struct Writer<'a> {
    bytes: Vec<u8>,
    order: ByteOrder,
    /// Added to each type.
    dims_code: u32,
    z: Option<&'a [f64]>,
    m: Option<&'a [f64]>,
    /// Number of points written so far.
    index: usize,
}

impl<'a> Writer<'a> {
    fn new(geometry: &'a GeoGeometry<f64>, order: ByteOrder, dims_code: u32) -> Self {
        Self {
            bytes: Vec::new(),
            order,
            dims_code,
            z: geometry.z(),
            m: geometry.m(),
            index: 0,
        }
    }

    fn integer(&mut self, value: u32) {
        self.bytes.extend(match self.order {
            ByteOrder::BigEndian => value.to_be_bytes(),
            ByteOrder::LittleEndian => value.to_le_bytes(),
        });
    }

    fn number(&mut self, value: f64) {
        self.bytes.extend(match self.order {
            ByteOrder::BigEndian => value.to_be_bytes(),
            ByteOrder::LittleEndian => value.to_le_bytes(),
        });
    }

    fn header(&mut self, kind: u32, srid: Option<u32>) {
        self.bytes.push(match self.order {
            ByteOrder::BigEndian => 0,
            ByteOrder::LittleEndian => 1,
        });
        let flag = if srid.is_some() { EWKB_SRID } else { 0 };
        self.integer((self.dims_code + kind) | flag);
        if let Some(srid) = srid {
            self.integer(srid);
        }
    }

    fn list<I>(
        &mut self,
        items: &[I],
        mut write_item: impl FnMut(&mut Self, &I) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let count = u32::try_from(items.len())
            .map_err(|_| error(self.bytes.len(), WkbProblem::TooLarge))?;
        self.integer(count);
        items.iter().try_for_each(|item| write_item(self, item))
    }

    fn point(&mut self, p: Point2<f64>) {
        self.number(p.x());
        self.number(p.y());
        let index = self.index;
        for list in [self.z, self.m].into_iter().flatten() {
            self.number(list.get(index).copied().unwrap_or(f64::NAN)); // Always present.
        }
        self.index += 1;
    }

    fn points(&mut self, points: &[Point2<f64>]) -> Result<(), Error> {
        self.list(points, |w, p| {
            w.point(*p);
            Ok(())
        })
    }

    fn polygon(&mut self, polygon: &Polygon<f64>) -> Result<(), Error> {
        self.list(polygon.rings(), |w, ring| w.points(ring.points()))
    }

    fn geometry(&mut self, geometry: &Geometry<f64>, srid: Option<u32>) -> Result<(), Error> {
        match geometry {
            Geometry::Point(g) => {
                self.header(POINT, srid);
                self.point(*g);
                Ok(())
            }
            Geometry::LineString(g) => {
                self.header(LINE_STRING, srid);
                self.points(g.points())
            }
            Geometry::Polygon(g) => {
                self.header(POLYGON, srid);
                self.polygon(g)
            }
            Geometry::MultiPoint(g) => {
                self.header(MULTI_POINT, srid);
                self.list(&g.0, |w, p| {
                    w.header(POINT, None);
                    w.point(*p);
                    Ok(())
                })
            }
            Geometry::MultiLineString(g) => {
                self.header(MULTI_LINE_STRING, srid);
                self.list(&g.0, |w, line| {
                    w.header(LINE_STRING, None);
                    w.points(line.points())
                })
            }
            Geometry::MultiPolygon(g) => {
                self.header(MULTI_POLYGON, srid);
                self.list(&g.0, |w, polygon| {
                    w.header(POLYGON, None);
                    w.polygon(polygon)
                })
            }
            Geometry::GeometryCollection(g) => {
                self.header(GEOMETRY_COLLECTION, srid);
                self.list(&g.0, |w, part| w.geometry(part, None))
            }
            // `Geometry` is non-exhaustive: a variant added there must be added here.
            _ => Err(error(self.bytes.len(), WkbProblem::UnsupportedGeometry)),
        }
    }
}
