// SPDX-License-Identifier: MIT OR Apache-2.0
//! The basic shapes, with their bounding boxes.

mod common;

use core::error::Error;
use core::f64::consts::PI;

use geom_core::{
    Arc, BoundingBox, Centroid, Circle, Ellipse, Point, Point2, Rectangle, Triangle, Vector,
};
use geom_viz::{Draw, Style, Svg};

fn show<S: Draw + BoundingBox<f64, 2> + Centroid<f64, 2>>(svg: &mut Svg, shape: &S, name: &str) {
    if let Some(around) = shape.bounding_box() {
        svg.draw(&around, Style::stroke("#bbb"));
    }
    svg.draw(shape, Style::fill("steelblue"));
    if let Some(center) = shape.centroid() {
        svg.draw(&center, Style::fill("crimson"))
            .label(center, name);
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let at = |x: f64, y: f64| -> Point2<f64> { Point::new([x, y]) };
    let axis = Vector::new([2.0, 1.0]).normalize().ok_or("no direction")?;
    let mut svg = Svg::new();
    show(
        &mut svg,
        &Triangle::new(at(0.0, 0.0), at(4.0, 0.5), at(1.0, 3.0)),
        "triangle",
    );
    show(
        &mut svg,
        &Rectangle::new(at(8.0, 1.5), axis, 4.0, 2.0)?,
        "rectangle",
    );
    show(&mut svg, &Circle::new(at(2.0, 6.0), 1.5)?, "circle");
    show(
        &mut svg,
        &Ellipse::new(at(8.0, 6.0), axis, 3.0, 1.0)?,
        "ellipse",
    );
    show(
        &mut svg,
        &Arc::new(at(13.0, 4.0), 2.0, 0.25 * PI, 1.25 * PI)?,
        "arc",
    );
    common::save("shapes", &svg)
}
