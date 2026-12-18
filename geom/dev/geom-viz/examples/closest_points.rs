// SPDX-License-Identifier: MIT OR Apache-2.0
//! Links points to the closest point of several shapes.

mod common;

use core::error::Error;

use geom_core::{Circle, ClosestPoint, Ellipse, Point, Segment, Triangle, Vector};
use geom_viz::{Draw, Style, Svg};

fn show<S: Draw + ClosestPoint<f64, 2>>(svg: &mut Svg, shape: &S, center: [f64; 2]) {
    svg.draw(shape, Style::fill("steelblue"));
    for i in 0..24 {
        let (sin, cos) = (f64::from(i) * core::f64::consts::TAU / 24.0).sin_cos();
        let p = Point::new(center) + Vector::new([cos, sin]) * 4.0;
        if let Some(q) = shape.closest_point(p) {
            svg.draw(&Segment::new(p, q), Style::stroke("orange"));
            svg.draw(&q, Style::fill("crimson"));
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let axis = Vector::new([1.0, 1.0]).normalize().ok_or("no direction")?;
    let mut svg = Svg::new();
    let corners = [[-2.0, -1.0], [2.0, -1.5], [0.0, 2.0]].map(Point::new);
    show(&mut svg, &Triangle { points: corners }, [0.0, 0.0]);
    show(
        &mut svg,
        &Circle::new(Point::new([10.0, 0.0]), 1.5)?,
        [10.0, 0.0],
    );
    show(
        &mut svg,
        &Ellipse::new(Point::new([20.0, 0.0]), axis, 3.0, 1.0)?,
        [20.0, 0.0],
    );
    common::save("closest_points", &svg)
}
