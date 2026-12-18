// SPDX-License-Identifier: MIT OR Apache-2.0
//! Content of SVG files.
#![allow(clippy::unwrap_used)] // Test code.

use geom_core::{Aabb, LineString, Point, Polygon, Segment};
use geom_viz::{Style, Svg};

#[test]
fn y_points_up() {
    let mut svg = Svg::new();
    let (low, high) = (Point::new([0.0, 0.0]), Point::new([10.0, 10.0]));
    svg.draw(&Segment::new(low, high), Style::stroke("red"));
    assert!(svg.to_string().contains("M 24.00 776.00 L 776.00 24.00"));
}

#[test]
fn texts_are_escaped() {
    let mut svg = Svg::new();
    svg.label(Point::origin(), "a < b & \"c\"");
    assert!(
        svg.to_string()
            .contains(">a &lt; b &amp; &quot;c&quot;</text>")
    );
}

#[test]
fn empty_and_flat_shapes_give_finite_numbers() {
    let p = Point::new([5.0, 5.0]);
    let mut svg = Svg::new();
    svg.draw(&Polygon::empty(), Style::fill("red"));
    svg.draw(&LineString::new(vec![]).unwrap(), Style::stroke("red"));
    let empty = svg.to_string();
    svg.draw(&Aabb::from_corners(p, p), Style::fill("red"));
    for text in [empty, svg.to_string()] {
        assert!(text.ends_with("</svg>\n") && !text.contains("NaN") && !text.contains("inf"));
    }
}

#[test]
fn extreme_sizes_give_finite_numbers() {
    for size in [1e308, 1e-320] {
        let mut svg = Svg::new();
        let line = Segment::new(Point::new([-size, 0.0]), Point::new([size, 0.0]));
        svg.draw(&line, Style::stroke("red"));
        assert!(
            svg.to_string().contains("M 24.00 24.00 L 776.00 24.00"),
            "{svg}"
        );
    }
}
