// SPDX-License-Identifier: MIT OR Apache-2.0
//! SVG and glTF export for examples and visual debugging (development tool).
//!
//! Milestone(s): J3. Development crate, not published, uses `std`.
//!
//! ```
//! use geom_core::{Circle, Point};
//! use geom_viz::{Style, Svg};
//!
//! let mut svg = Svg::new();
//! svg.draw(&Circle::new(Point::new([0.0, 0.0]), 1.0)?, Style::fill("teal"));
//! svg.label(Point::new([0.0, 0.0]), "center");
//! assert!(svg.to_string().starts_with("<svg"));
//! # Ok::<(), geom_core::Error>(())
//! ```

use core::f64::consts::TAU;
use core::fmt;

use geom_core::{
    Aabb, Arc, Circle, Ellipse, Geometry, LineString, LinearRing, Point2, Polygon, Rectangle,
    Segment, Triangle,
};

/// Width of the drawing, in pixels. The height follows from the shapes.
const WIDTH: f64 = 800.0;
const MARGIN: f64 = 24.0;
/// Segments drawn for a full turn of a curve.
const CURVE_STEPS: u32 = 128;

/// Colors of a shape, in any SVG notation. Lines use `stroke` only, points `fill` only.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    /// Color of surfaces and points.
    pub fill: String,
    /// Color of lines.
    pub stroke: String,
    /// Width of lines, in pixels.
    pub width: f64,
}

impl Style {
    /// Thin line of this color, surfaces not filled.
    #[must_use]
    pub fn stroke(color: &str) -> Self {
        Self {
            fill: "none".into(),
            stroke: color.into(),
            width: 1.5,
        }
    }

    /// Surface or points of this color.
    #[must_use]
    pub fn fill(color: &str) -> Self {
        Self {
            fill: color.into(),
            stroke: "#333".into(),
            width: 1.0,
        }
    }
}

/// Part of a drawing.
#[derive(Debug, Clone)]
pub enum Part {
    /// Isolated point.
    Dot(Point2<f64>),
    /// Open path.
    Path(Vec<Point2<f64>>),
    /// Closed paths of one surface. Inner ones are holes.
    Surface(Vec<Vec<Point2<f64>>>),
}

/// Shapes that can be drawn.
pub trait Draw {
    /// The shape as points and paths. Curves become short segments.
    fn parts(&self) -> Vec<Part>;
}

fn around(at: impl Fn(f64) -> Point2<f64>) -> Vec<Point2<f64>> {
    (0..=CURVE_STEPS)
        .map(|i| at(f64::from(i) / f64::from(CURVE_STEPS)))
        .collect()
}

impl Draw for Point2<f64> {
    fn parts(&self) -> Vec<Part> {
        vec![Part::Dot(*self)]
    }
}

impl Draw for Segment<f64> {
    fn parts(&self) -> Vec<Part> {
        vec![Part::Path(vec![self.start, self.end])]
    }
}

impl Draw for LineString<f64> {
    fn parts(&self) -> Vec<Part> {
        vec![Part::Path(self.points().to_vec())]
    }
}

impl Draw for LinearRing<f64> {
    fn parts(&self) -> Vec<Part> {
        vec![Part::Path(self.points().to_vec())]
    }
}

impl Draw for Polygon<f64> {
    fn parts(&self) -> Vec<Part> {
        vec![Part::Surface(
            self.rings()
                .iter()
                .map(|ring| ring.points().to_vec())
                .collect(),
        )]
    }
}

macro_rules! draw_as_polygon {
    ($($type:ident)*) => {$(
        impl Draw for $type<f64> {
            fn parts(&self) -> Vec<Part> {
                Polygon::from(*self).parts()
            }
        }
    )*};
}
draw_as_polygon!(Aabb Triangle Rectangle);

impl Draw for Arc<f64> {
    fn parts(&self) -> Vec<Part> {
        vec![Part::Path(around(|t| self.at(t)))]
    }
}

impl Draw for Circle<f64> {
    fn parts(&self) -> Vec<Part> {
        let outline = Arc::new(self.center(), self.radius(), 0.0, TAU);
        outline
            .map(|arc| vec![Part::Surface(vec![around(|t| arc.at(t))])])
            .unwrap_or_default()
    }
}

impl Draw for Ellipse<f64> {
    fn parts(&self) -> Vec<Part> {
        vec![Part::Surface(vec![around(|t| self.at(t * TAU))])]
    }
}

impl Draw for Geometry<f64> {
    fn parts(&self) -> Vec<Part> {
        fn all(items: &[impl Draw]) -> Vec<Part> {
            items.iter().flat_map(Draw::parts).collect()
        }
        match self {
            Self::Point(g) => g.parts(),
            Self::LineString(g) => g.parts(),
            Self::Polygon(g) => g.parts(),
            Self::MultiPoint(g) => all(&g.0),
            Self::MultiLineString(g) => all(&g.0),
            Self::MultiPolygon(g) => all(&g.0),
            Self::GeometryCollection(g) => all(&g.0),
            _ => Vec::new(), // Types added later.
        }
    }
}

/// SVG drawing. The y axis points up, and the scale adapts to the shapes.
///
/// `Display` writes the file. Shapes added last are on top, labels above all shapes.
#[derive(Debug, Clone, Default)]
pub struct Svg {
    shapes: Vec<(Vec<Part>, Style)>,
    labels: Vec<(Point2<f64>, String)>,
}

impl Svg {
    /// Empty drawing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a shape.
    pub fn draw(&mut self, shape: &impl Draw, style: Style) -> &mut Self {
        self.shapes.push((shape.parts(), style));
        self
    }

    /// Adds a text next to a point.
    pub fn label(&mut self, p: Point2<f64>, text: impl Into<String>) -> &mut Self {
        self.labels.push((p, text.into()));
        self
    }

    fn bounds(&self) -> Option<Aabb<f64>> {
        let points = self
            .shapes
            .iter()
            .flat_map(|(parts, _)| parts)
            .flat_map(|part| match part {
                Part::Dot(p) => vec![*p],
                Part::Path(points) => points.clone(),
                Part::Surface(rings) => rings.concat(),
            });
        Aabb::from_points(points.chain(self.labels.iter().map(|(p, _)| *p)))
    }
}

fn escape(text: &str) -> String {
    let text = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    text.replace('"', "&quot;")
}

impl fmt::Display for Svg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Halves, so that differences do not overflow.
        let half = |p: Point2<f64>| p.map(|x| x / 2.0);
        let (min, size) = self.bounds().map_or(([0.0; 2], [0.0; 2]), |b| {
            let (min, max) = (half(b.min()), half(b.max()));
            (min.to_array(), (max - min).to_array())
        });
        let inner = WIDTH - 2.0 * MARGIN;
        let largest = size[0].max(size[1]);
        let largest = if largest > 0.0 { largest } else { 1.0 };
        let height = size[1] / largest * inner + 2.0 * MARGIN;
        let place = |p: &Point2<f64>| {
            let p = half(*p);
            let x = MARGIN + (p.x() - min[0]) / largest * inner;
            let y = height - MARGIN - (p.y() - min[1]) / largest * inner;
            (x, y)
        };
        let path = |points: &[Point2<f64>]| {
            let points = points.iter().map(|p| {
                let (x, y) = place(p);
                format!("{x:.2} {y:.2}")
            });
            points.collect::<Vec<_>>().join(" L ")
        };

        let size =
            format!("width=\"{WIDTH}\" height=\"{height:.2}\" viewBox=\"0 0 {WIDTH} {height:.2}\"");
        writeln!(f, "<svg xmlns=\"http://www.w3.org/2000/svg\" {size}>")?;
        writeln!(f, "<rect width=\"100%\" height=\"100%\" fill=\"white\"/>")?;
        for (parts, style) in &self.shapes {
            let (fill, stroke, width) = (escape(&style.fill), escape(&style.stroke), style.width);
            let line = format!("stroke=\"{stroke}\" stroke-width=\"{width}\"");
            for part in parts {
                match part {
                    Part::Dot(p) => {
                        let (x, y) = place(p);
                        writeln!(
                            f,
                            "<circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"3.5\" fill=\"{fill}\"/>"
                        )?;
                    }
                    Part::Path(points) if points.is_empty() => {}
                    Part::Path(points) => {
                        writeln!(f, "<path d=\"M {}\" fill=\"none\" {line}/>", path(points))?;
                    }
                    Part::Surface(rings) if rings.is_empty() => {}
                    Part::Surface(rings) => {
                        let rings = rings.iter().map(|ring| format!("M {} Z", path(ring)));
                        let rings = rings.collect::<Vec<_>>().join(" ");
                        let fill = format!("fill=\"{fill}\" fill-rule=\"evenodd\"");
                        writeln!(
                            f,
                            "<path d=\"{rings}\" {fill} fill-opacity=\"0.6\" {line}/>"
                        )?;
                    }
                }
            }
        }
        for (p, text) in &self.labels {
            let (x, y) = place(p);
            let (x, y, text) = (x + 6.0, y - 6.0, escape(text));
            let font = "font-family=\"sans-serif\" font-size=\"14\"";
            writeln!(f, "<text x=\"{x:.2}\" y=\"{y:.2}\" {font}>{text}</text>")?;
        }
        writeln!(f, "</svg>")
    }
}
