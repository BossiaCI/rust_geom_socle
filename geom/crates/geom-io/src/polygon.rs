// SPDX-License-Identifier: MIT OR Apache-2.0
//! Polygons as files contain them.

use alloc::vec::Vec;

use geom_core::num::Scalar;
use geom_core::{Error, LinearRing, Polygon};

/// Polygon with these rings, `None` for an empty one. Empty rings are skipped, except an
/// empty outer ring around holes.
pub(crate) fn from_rings<T: Scalar>(
    rings: Vec<Option<LinearRing<T>>>,
) -> Result<Polygon<T>, Error> {
    let is_hollow = rings.first().is_some_and(Option::is_none);
    let mut rings = rings.into_iter().flatten();
    match rings.next() {
        None => Ok(Polygon::empty()),
        Some(_) if is_hollow => Err(Error::TooFewPoints {
            required: 4,
            actual: 0,
        }),
        Some(exterior) => Ok(Polygon::new(exterior, rings.collect())),
    }
}
