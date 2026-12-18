// SPDX-License-Identifier: MIT OR Apache-2.0
//! Draws a geometry written in WKT, given as an argument.
//!
//! cargo run -p geom-viz --example wkt -- "POLYGON ((0 0, 4 0, 2 3, 0 0))"

mod common;

use core::error::Error;

use geom_core::{Area, Centroid, Length, Perimeter};
use geom_io::wkt;
use geom_viz::{Style, Svg};

const DEFAULT: &str = "GEOMETRYCOLLECTION (\
    MULTIPOLYGON (((0 0, 6 0, 6 5, 0 5, 0 0), (1 1, 1 3, 3 3, 3 1, 1 1)), ((7 1, 9 1, 8 4, 7 1))), \
    LINESTRING (0 6, 3 7, 6 6, 9 7), MULTIPOINT ((2 6), (8 5)))";

fn main() -> Result<(), Box<dyn Error>> {
    let text = std::env::args().nth(1).unwrap_or_else(|| DEFAULT.into());
    let geometry = wkt::read::<f64>(&text)?;
    println!("area: {}", geometry.area());
    println!("perimeter: {}", geometry.perimeter());
    println!("length: {}", geometry.length());
    let mut svg = Svg::new();
    svg.draw(
        &geometry,
        Style {
            stroke: "#333".into(),
            ..Style::fill("seagreen")
        },
    );
    if let Some(center) = geometry.centroid() {
        svg.draw(&center, Style::fill("crimson"))
            .label(center, "centroid");
    }
    common::save("wkt", &svg)
}
