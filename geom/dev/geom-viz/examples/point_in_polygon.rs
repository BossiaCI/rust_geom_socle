// SPDX-License-Identifier: MIT OR Apache-2.0
//! Colors a grid of points by their position relative to a polygon with a hole.

mod common;

use core::error::Error;

use geom_core::{Contains, Geometry, Location, Point};
use geom_io::wkt;
use geom_viz::{Style, Svg};

fn main() -> Result<(), Box<dyn Error>> {
    let polygon: Geometry<f64> = wkt::read(
        "POLYGON ((0 0, 12 0, 12 8, 8 8, 6 4, 4 8, 0 8, 0 0), (2 2, 2 4, 4 4, 4 2, 2 2))",
    )?;
    let mut svg = Svg::new();
    svg.draw(&polygon, Style::fill("#ddd"));
    for (x, y) in (-2..=26).flat_map(|x| (-2..=18).map(move |y| (x, y))) {
        let p = Point::new([f64::from(x) / 2.0, f64::from(y) / 2.0]);
        let color = match polygon.locate(&p) {
            Some(Location::Inside) => "seagreen",
            Some(Location::Boundary) => "orange",
            Some(Location::Outside) | None => "#999",
        };
        svg.draw(&p, Style::fill(color));
    }
    common::save("point_in_polygon", &svg)
}
