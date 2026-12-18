// SPDX-License-Identifier: MIT OR Apache-2.0
//! Triangulation, convex hull, simplification and clipping of one polygon.

mod common;

use core::error::Error;

use geom_algo::{ClipByRect, SidePoints, Simplify, convex_hull, triangulate};
use geom_core::{Aabb, LinearRing, Point, Polygon, Vector};
use geom_viz::{Style, Svg};

/// Wavy polygon with two holes, around a center.
fn wavy(x: f64, y: f64) -> Result<Polygon<f64>, geom_core::Error> {
    let ring = |x: f64, y: f64, size: f64, waves: f64| {
        let points = (0..72).map(|i| {
            let angle = f64::from(i) * core::f64::consts::TAU / 72.0;
            let radius = size * (1.0 + 0.3 * (waves * angle).sin());
            Point::new([x, y]) + Vector::new([angle.cos(), angle.sin()]) * radius
        });
        LinearRing::from_open(points.collect())
    };
    let holes = vec![
        ring(x - 1.2, y, 0.8, 3.0)?,
        ring(x + 1.4, y + 0.3, 0.7, 2.0)?,
    ];
    Ok(Polygon::new(ring(x, y, 4.0, 5.0)?, holes))
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut svg = Svg::new();

    let mesh = triangulate(&wavy(0.0, 0.0)?)?;
    for triangle in mesh.shapes() {
        svg.draw(&triangle, Style::fill("steelblue"));
    }
    svg.label(Point::new([-5.0, 5.5]), "triangulation");

    let polygon = wavy(12.0, 0.0)?;
    let points = polygon
        .exterior()
        .map(LinearRing::points)
        .unwrap_or_default();
    let hull = convex_hull(points, SidePoints::Skip).ok_or("invalid points")?;
    svg.draw(&LinearRing::from_open(hull)?, Style::stroke("crimson"));
    svg.draw(&polygon, Style::fill("#ddd"))
        .label(Point::new([7.0, 5.5]), "convex hull");

    let polygon = wavy(0.0, -12.0)?;
    svg.draw(&polygon, Style::fill("#ddd"));
    svg.draw(&polygon.simplify(0.4), Style::stroke("crimson"));
    svg.label(Point::new([-5.0, -6.5]), "simplification");

    let polygon = wavy(12.0, -12.0)?;
    let rect = Aabb::from_corners(Point::new([10.5, -17.0]), Point::new([17.0, -12.0]));
    svg.draw(&polygon, Style::fill("#ddd"))
        .draw(&rect, Style::stroke("crimson"));
    for part in &polygon.clip_by_rect(&rect).ok_or("invalid points")?.0 {
        svg.draw(part, Style::fill("seagreen"));
    }
    svg.label(Point::new([7.0, -6.5]), "clipping");
    common::save("algorithms", &svg)
}
