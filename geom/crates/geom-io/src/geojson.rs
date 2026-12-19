// SPDX-License-Identifier: MIT OR Apache-2.0
//! GeoJSON (RFC 7946).
//!
//! ```
//! use geom_io::{Value, geojson};
//!
//! let text = r#"{
//!   "type": "Feature",
//!   "geometry": {"type": "Point", "coordinates": [-17.45, 14.69, 22]},
//!   "properties": {"name": "Dakar"}
//! }"#;
//! let features = geojson::read(text)?;
//! assert_eq!(features[0].property("name"), Some(&Value::Text("Dakar".into())));
//! assert_eq!(features[0].geometry.as_ref().unwrap().z(), Some(&[22.0][..]));
//! # Ok::<(), geom_io::Error>(())
//! ```
//!
//! The third number of a position is Z. Further numbers are ignored, as the RFC allows. A
//! point without Z among others that have one gets NaN, which is not written back.
//!
//! Not kept: `bbox`, `crs`, and members that the RFC does not define. Coordinates are
//! longitudes and latitudes in degrees (WGS 84): this module does not check it.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::{self, Write};

use geom_core::{
    Geometry, GeometryCollection, LineString, LinearRing, MultiLineString, MultiPoint,
    MultiPolygon, Point2, Polygon,
};
use geom_geo::GeoGeometry;
use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, Serializer};

use crate::feature::get;
use crate::{Error, Feature, GeoJsonProblem, Value, polygon};

type Map = [(String, Value)];

/// Most lists and objects in each other in a geometry, or in the attributes of a feature,
/// themselves included. The JSON parser accepts 127 of them, and [`write()`] puts a geometry
/// in a feature, in a list, in a collection.
const MAX_NESTING: usize = 124;

/// Whether a value has at most this number of lists and objects in each other.
fn fits(value: &Value, nesting: usize) -> bool {
    match value {
        Value::List(items) => nesting > 0 && items.iter().all(|value| fits(value, nesting - 1)),
        Value::Map(map) => map_fits(map, nesting),
        _ => true,
    }
}

fn map_fits(map: &Map, nesting: usize) -> bool {
    nesting > 0 && map.iter().all(|(_, value)| fits(value, nesting - 1))
}

/// Reads a `FeatureCollection`, a `Feature`, or a geometry, returned as a feature without
/// attributes.
///
/// Missing `geometry` and `properties` are accepted. Integers beyond the range of `i64`
/// become floating-point numbers.
///
/// # Errors
///
/// [`Error::GeoJson`], with the number of the feature.
pub fn read(text: &str) -> Result<Vec<Feature<f64>>, Error> {
    let fail = |feature, problem| Error::GeoJson { feature, problem };
    let value: Value = serde_json::from_str(text).map_err(|e| {
        let (line, column) = (e.line(), e.column());
        fail(0, GeoJsonProblem::Syntax { line, column })
    })?;
    let Value::Map(map) = value else {
        return Err(fail(0, GeoJsonProblem::UnexpectedType));
    };
    if type_of(&map) != Some("FeatureCollection") {
        // So that it can be written in a collection.
        let is_feature = type_of(&map) == Some("Feature");
        if !map_fits(&map, MAX_NESTING + usize::from(is_feature)) {
            return Err(fail(0, GeoJsonProblem::TooDeep));
        }
        let feature = read_feature(map).map_err(|problem| fail(0, problem))?;
        return Ok(Vec::from([feature]));
    }
    let Some(Value::List(features)) = take(map, "features") else {
        return Err(fail(0, GeoJsonProblem::InvalidMember("features")));
    };
    let features = features.into_iter().enumerate().map(|(i, feature)| {
        let feature = match feature {
            Value::Map(map) if type_of(&map) == Some("Feature") => read_feature(map),
            _ => Err(GeoJsonProblem::UnexpectedType),
        };
        feature.map_err(|problem| fail(i, problem))
    });
    features.collect()
}

fn type_of(map: &Map) -> Option<&str> {
    match get(map, "type") {
        Some(Value::Text(name)) => Some(name),
        _ => None,
    }
}

fn take(map: Vec<(String, Value)>, name: &str) -> Option<Value> {
    let found = map.into_iter().rfind(|(key, _)| key == name);
    found.map(|(_, value)| value)
}

/// Reads a feature or a geometry.
fn read_feature(map: Vec<(String, Value)>) -> Result<Feature<f64>, GeoJsonProblem> {
    if type_of(&map) != Some("Feature") {
        return Ok(Feature {
            id: None,
            geometry: Some(read_geometry(&map)?),
            properties: Vec::new(),
        });
    }
    let geometry = match get(&map, "geometry") {
        None | Some(Value::Null) => None,
        Some(Value::Map(geometry)) => Some(read_geometry(geometry)?),
        Some(_) => return Err(GeoJsonProblem::InvalidMember("geometry")),
    };
    let id = get(&map, "id").cloned();
    if !id.as_ref().is_none_or(is_id) {
        return Err(GeoJsonProblem::InvalidMember("id"));
    }
    let properties = match take(map, "properties") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Map(properties)) => properties,
        Some(_) => return Err(GeoJsonProblem::InvalidMember("properties")),
    };
    Ok(Feature {
        id,
        geometry,
        properties,
    })
}

fn is_id(value: &Value) -> bool {
    match value {
        Value::Integer(_) | Value::Text(_) => true,
        Value::Number(x) => x.is_finite(),
        _ => false,
    }
}

fn read_geometry(map: &Map) -> Result<GeoGeometry<f64>, GeoJsonProblem> {
    let mut reader = Reader {
        z: Vec::new(),
        has_z: false,
    };
    let planar = reader.geometry(map)?;
    // One Z per point: this cannot fail.
    GeoGeometry::new(planar, reader.has_z.then_some(reader.z), None)
        .map_err(|_| GeoJsonProblem::InvalidPosition)
}

struct Reader {
    /// One per point, NaN if it has none.
    z: Vec<f64>,
    has_z: bool,
}

impl Reader {
    /// The JSON parser limits the nesting, hence this recursion.
    fn geometry(&mut self, map: &Map) -> Result<Geometry<f64>, GeoJsonProblem> {
        let name = type_of(map).ok_or(GeoJsonProblem::UnexpectedType)?;
        if name == "GeometryCollection" {
            let Some(Value::List(parts)) = get(map, "geometries") else {
                return Err(GeoJsonProblem::InvalidMember("geometries"));
            };
            let parts = parts.iter().map(|part| match part {
                Value::Map(part) => self.geometry(part),
                _ => Err(GeoJsonProblem::InvalidMember("geometries")),
            });
            return Ok(GeometryCollection(parts.collect::<Result<_, _>>()?).into());
        }
        let coordinates = get(map, "coordinates").unwrap_or(&Value::Null);
        Ok(match name {
            "Point" => {
                if matches!(coordinates, Value::List(list) if list.is_empty()) {
                    return Err(GeoJsonProblem::EmptyPoint);
                }
                self.point(coordinates)?.into()
            }
            "LineString" => self.line_string(coordinates)?.into(),
            "Polygon" => self.polygon(coordinates)?.into(),
            "MultiPoint" => MultiPoint(self.points(coordinates)?).into(),
            "MultiLineString" => {
                let lines = list(coordinates)?.iter().map(|line| self.line_string(line));
                MultiLineString(lines.collect::<Result<_, _>>()?).into()
            }
            "MultiPolygon" => {
                let polygons = list(coordinates)?.iter().map(|p| self.polygon(p));
                MultiPolygon(polygons.collect::<Result<_, _>>()?).into()
            }
            _ => return Err(GeoJsonProblem::UnexpectedType),
        })
    }

    fn point(&mut self, position: &Value) -> Result<Point2<f64>, GeoJsonProblem> {
        let Value::List(numbers) = position else {
            return Err(GeoJsonProblem::InvalidPosition);
        };
        let mut numbers = numbers.iter().map(|number| match number {
            #[allow(clippy::cast_precision_loss)] // Like any other decimal number.
            Value::Integer(x) => Ok(*x as f64),
            Value::Number(x) => Ok(*x),
            _ => Err(GeoJsonProblem::InvalidPosition),
        });
        let (Some(x), Some(y)) = (numbers.next(), numbers.next()) else {
            return Err(GeoJsonProblem::InvalidPosition);
        };
        let z = numbers.next().transpose()?;
        self.has_z |= z.is_some();
        self.z.push(z.unwrap_or(f64::NAN));
        Ok(Point2::new([x?, y?]))
    }

    fn points(&mut self, coordinates: &Value) -> Result<Vec<Point2<f64>>, GeoJsonProblem> {
        list(coordinates)?.iter().map(|p| self.point(p)).collect()
    }

    fn line_string(&mut self, coordinates: &Value) -> Result<LineString<f64>, GeoJsonProblem> {
        LineString::new(self.points(coordinates)?).map_err(GeoJsonProblem::InvalidGeometry)
    }

    fn polygon(&mut self, coordinates: &Value) -> Result<Polygon<f64>, GeoJsonProblem> {
        let rings = list(coordinates)?.iter().map(|ring| {
            let start = self.z.len();
            let points = self.points(ring)?;
            if points.is_empty() {
                return Ok(None);
            }
            if !is_closed(&self.z[start..]) {
                return Err(GeoJsonProblem::InvalidGeometry(
                    geom_core::Error::RingNotClosed,
                ));
            }
            let ring = LinearRing::new(points).map_err(GeoJsonProblem::InvalidGeometry)?;
            Ok(Some(ring))
        });
        let rings = rings.collect::<Result<_, GeoJsonProblem>>()?;
        polygon::from_rings(rings).map_err(GeoJsonProblem::InvalidGeometry)
    }
}

/// Whether the first and last altitudes of a ring are the same, or both missing.
#[allow(clippy::float_cmp)] // The RFC wants identical values.
fn is_closed(z: &[f64]) -> bool {
    match z {
        [first, .., last] => first == last || first.is_nan() && last.is_nan(),
        _ => true,
    }
}

fn list(value: &Value) -> Result<&[Value], GeoJsonProblem> {
    match value {
        Value::List(items) => Ok(items),
        _ => Err(GeoJsonProblem::InvalidMember("coordinates")),
    }
}

/// `FeatureCollection` with these features. Reading it back gives exactly the same
/// coordinates.
///
/// The RFC wants outer rings counterclockwise and holes clockwise: see
/// [`Polygon::oriented`]. Infinite and NaN attributes become `null`.
///
/// # Errors
///
/// [`Error::GeoJson`] if a geometry has M coordinates, or an infinite or NaN one, if a ring
/// does not end at the altitude where it starts, if an identifier is neither a number nor a
/// text, or if attributes or collections are nested so deeply that [`read`] would refuse them.
pub fn write(features: &[Feature<f64>]) -> Result<String, Error> {
    let mut text = String::from(r#"{"type":"FeatureCollection","features":["#);
    for (i, feature) in features.iter().enumerate() {
        text.push_str(if i == 0 { "\n" } else { ",\n" });
        write_feature(&mut text, feature).map_err(|problem| Error::GeoJson {
            feature: i,
            problem,
        })?;
    }
    text.push_str("\n]}\n");
    Ok(text)
}

/// Writing to a `String` never fails.
fn append(out: &mut String, text: fmt::Arguments<'_>) {
    let _ = out.write_fmt(text);
}

fn write_feature(out: &mut String, feature: &Feature<f64>) -> Result<(), GeoJsonProblem> {
    out.push_str(r#"{"type":"Feature","#);
    if let Some(id) = &feature.id {
        if !is_id(id) {
            return Err(GeoJsonProblem::InvalidMember("id"));
        }
        append(out, format_args!(r#""id":{},"#, to_json(id)));
    }
    out.push_str(r#""geometry":"#);
    match &feature.geometry {
        None => out.push_str("null"),
        Some(geometry) if geometry.m().is_some() => {
            return Err(GeoJsonProblem::UnsupportedMeasure);
        }
        Some(geometry) => Writer {
            out,
            z: geometry.z().unwrap_or_default().iter(),
            nesting: MAX_NESTING,
        }
        .geometry(geometry.planar())?,
    }
    if !map_fits(&feature.properties, MAX_NESTING) {
        return Err(GeoJsonProblem::TooDeep);
    }
    let properties = to_json(&MapRef(&feature.properties));
    append(out, format_args!(r#","properties":{properties}}}"#));
    Ok(())
}

/// JSON of a value. This cannot fail: names are texts, and our types never return errors.
fn to_json(value: &impl Serialize) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_string())
}

struct Writer<'a> {
    out: &'a mut String,
    /// Those of the points still to write.
    z: core::slice::Iter<'a, f64>,
    /// Number of lists and objects that can still be put in each other.
    nesting: usize,
}

impl Writer<'_> {
    /// Goes into a list or an object. The caller adds 1 to `nesting` at its end.
    fn enter(&mut self) -> Result<(), GeoJsonProblem> {
        self.nesting = self.nesting.checked_sub(1).ok_or(GeoJsonProblem::TooDeep)?;
        Ok(())
    }

    fn list<I>(
        &mut self,
        items: &[I],
        mut write_item: impl FnMut(&mut Self, &I) -> Result<(), GeoJsonProblem>,
    ) -> Result<(), GeoJsonProblem> {
        self.enter()?;
        self.out.push('[');
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                self.out.push(',');
            }
            write_item(self, item)?;
        }
        self.out.push(']');
        self.nesting += 1;
        Ok(())
    }

    fn point(&mut self, p: &Point2<f64>) -> Result<(), GeoJsonProblem> {
        let z = self.z.next().copied().filter(|z| !z.is_nan());
        if !(p.is_finite() && z.is_none_or(f64::is_finite)) {
            return Err(GeoJsonProblem::NotFinite);
        }
        self.enter()?;
        append(self.out, format_args!("[{},{}", p.x(), p.y()));
        if let Some(z) = z {
            append(self.out, format_args!(",{z}"));
        }
        self.out.push(']');
        self.nesting += 1;
        Ok(())
    }

    fn polygon(&mut self, polygon: &Polygon<f64>) -> Result<(), GeoJsonProblem> {
        self.list(polygon.rings(), |w, ring| {
            let z = w.z.as_slice();
            if !is_closed(z.get(..ring.points().len()).unwrap_or_default()) {
                return Err(GeoJsonProblem::InvalidGeometry(
                    geom_core::Error::RingNotClosed,
                ));
            }
            w.list(ring.points(), Self::point)
        })
    }

    fn geometry(&mut self, geometry: &Geometry<f64>) -> Result<(), GeoJsonProblem> {
        let (name, member) = match geometry {
            Geometry::Point(_) => ("Point", "coordinates"),
            Geometry::LineString(_) => ("LineString", "coordinates"),
            Geometry::Polygon(_) => ("Polygon", "coordinates"),
            Geometry::MultiPoint(_) => ("MultiPoint", "coordinates"),
            Geometry::MultiLineString(_) => ("MultiLineString", "coordinates"),
            Geometry::MultiPolygon(_) => ("MultiPolygon", "coordinates"),
            Geometry::GeometryCollection(_) => ("GeometryCollection", "geometries"),
            _ => return Err(GeoJsonProblem::UnsupportedGeometry),
        };
        self.enter()?;
        append(self.out, format_args!(r#"{{"type":"{name}","{member}":"#));
        match geometry {
            Geometry::Point(g) => self.point(g)?,
            Geometry::LineString(g) => self.list(g.points(), Self::point)?,
            Geometry::Polygon(g) => self.polygon(g)?,
            Geometry::MultiPoint(g) => self.list(&g.0, Self::point)?,
            Geometry::MultiLineString(g) => {
                self.list(&g.0, |w, line| w.list(line.points(), Self::point))?;
            }
            Geometry::MultiPolygon(g) => self.list(&g.0, Self::polygon)?,
            Geometry::GeometryCollection(g) => self.list(&g.0, Self::geometry)?,
            // `Geometry` is non-exhaustive: a variant added there must be added here.
            _ => return Err(GeoJsonProblem::UnsupportedGeometry),
        }
        self.out.push('}');
        self.nesting += 1;
        Ok(())
    }
}

// JSON ------------------------------------------------------------------------------------

struct MapRef<'a>(&'a Map);

impl Serialize for MapRef<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (key, value) in self.0 {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

impl Serialize for Value {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Null => serializer.serialize_unit(),
            Self::Bool(x) => serializer.serialize_bool(*x),
            Self::Integer(x) => serializer.serialize_i64(*x),
            Self::Number(x) => serializer.serialize_f64(*x),
            Self::Text(x) => serializer.serialize_str(x),
            Self::List(x) => x.serialize(serializer),
            Self::Map(x) => MapRef(x).serialize(serializer),
        }
    }
}

/// Unlike `serde_json::Value`, keeps the order of names without depending on `std`.
impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(ValueVisitor)
    }
}

struct ValueVisitor;

impl<'de> Visitor<'de> for ValueVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, x: bool) -> Result<Value, E> {
        Ok(Value::Bool(x))
    }

    fn visit_i64<E>(self, x: i64) -> Result<Value, E> {
        Ok(Value::Integer(x))
    }

    #[allow(clippy::cast_precision_loss)] // Documented in `read`.
    fn visit_u64<E>(self, x: u64) -> Result<Value, E> {
        Ok(i64::try_from(x).map_or(Value::Number(x as f64), Value::Integer))
    }

    fn visit_f64<E>(self, x: f64) -> Result<Value, E> {
        Ok(Value::Number(x))
    }

    fn visit_str<E>(self, x: &str) -> Result<Value, E> {
        Ok(Value::Text(x.into()))
    }

    fn visit_string<E>(self, x: String) -> Result<Value, E> {
        Ok(Value::Text(x))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Value, A::Error> {
        let mut list = Vec::new();
        while let Some(item) = items.next_element()? {
            list.push(item);
        }
        Ok(Value::List(list))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Value, A::Error> {
        let mut map = Vec::new();
        while let Some(entry) = entries.next_entry()? {
            map.push(entry);
        }
        Ok(Value::Map(map))
    }
}
