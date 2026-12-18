// SPDX-License-Identifier: MIT OR Apache-2.0
//! Polygons from the test generators, with their centroids.

mod common;

use core::error::Error;

use geom_core::{Centroid, Segment, Vector};
use geom_testkit::{nearly_convex, star, star_with_hole};
use geom_viz::{Style, Svg};
use proptest::strategy::{Strategy, ValueTree};
use proptest::test_runner::TestRunner;

fn main() -> Result<(), Box<dyn Error>> {
    let kinds = [
        star().prop_map(|(_, polygon)| polygon).boxed(),
        star_with_hole().boxed(),
        nearly_convex().boxed(),
    ];
    // Always the same polygons.
    let mut runner = TestRunner::deterministic();
    let mut svg = Svg::new();
    for (row, kind) in (0..).zip(&kinds) {
        for column in 0..4 {
            let polygon = kind
                .new_tree(&mut runner)
                .map_err(|e| e.to_string())?
                .current();
            let center = polygon.centroid().ok_or("empty polygon")?;
            // The generators place polygons anywhere: move them to a grid.
            let target = Vector::new([f64::from(column), f64::from(row)]) * 22.0;
            let shift = target - center.to_vector();
            for side in polygon.rings().iter().flat_map(|ring| ring.segments()) {
                let side = Segment::new(side.start + shift, side.end + shift);
                svg.draw(&side, Style::stroke("steelblue"));
            }
            svg.draw(&(center + shift), Style::fill("crimson"));
        }
    }
    common::save("random_polygons", &svg)
}
