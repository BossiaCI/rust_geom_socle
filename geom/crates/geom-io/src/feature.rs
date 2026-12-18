// SPDX-License-Identifier: MIT OR Apache-2.0
//! Geographic objects: a geometry with attributes.

use alloc::string::String;
use alloc::vec::Vec;

use geom_geo::GeoGeometry;

/// Row of a geographic layer, independent of any file format.
#[derive(Debug, Clone, PartialEq)]
pub struct Feature<T> {
    /// Identifier in the layer: a number or a text.
    pub id: Option<Value>,
    /// Shape, or `None` if it is not known.
    pub geometry: Option<GeoGeometry<T>>,
    /// Attributes, in the order of the file.
    pub properties: Vec<(String, Value)>,
}

impl<T> Feature<T> {
    /// Value of an attribute. If the name appears twice, the last one.
    #[must_use]
    pub fn property(&self, name: &str) -> Option<&Value> {
        get(&self.properties, name)
    }
}

/// Value of an attribute.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
#[allow(missing_docs)] // The names say it all.
pub enum Value {
    Null,
    Bool(bool),
    Integer(i64),
    Number(f64),
    Text(String),
    List(Vec<Value>),
    /// Names and values, in the order of the file.
    Map(Vec<(String, Value)>),
}

pub(crate) fn get<'a>(map: &'a [(String, Value)], name: &str) -> Option<&'a Value> {
    let found = map.iter().rfind(|(key, _)| key == name);
    found.map(|(_, value)| value)
}
