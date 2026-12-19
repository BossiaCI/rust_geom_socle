// SPDX-License-Identifier: MIT OR Apache-2.0
//! Conversions from and to other crates (ADR-011).
#![allow(clippy::float_cmp, clippy::unwrap_used)] // Test code.

#[cfg(feature = "glam")]
#[test]
fn glam_round_trips() {
    use geom_core::{Matrix, Point, Vector};
    use geom_io::glam::{FromGlam, ToGlam};

    let p = Point::new([1.0, 2.0, 3.0]);
    assert_eq!(p.to_glam(), glam::DVec3::new(1.0, 2.0, 3.0));
    assert_eq!(Point::from_glam(p.to_glam()), p);
    let v = Vector::new([1.0_f32, 2.0, 3.0, 4.0]);
    assert_eq!(Vector::from_glam(v.to_glam()), v);

    let m = Matrix::from_rows([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 10.0]]);
    let v = Vector::new([1.0, -1.0, 2.0]);
    // The same product: rows and columns are not swapped.
    assert_eq!(m.to_glam() * v.to_glam(), (m * v).to_glam());
    assert_eq!(Matrix::from_glam(m.to_glam()), m);
}

#[cfg(feature = "nalgebra")]
#[test]
fn nalgebra_round_trips() {
    use geom_core::{Matrix, Point, Vector};
    use geom_io::nalgebra::{FromNalgebra, ToNalgebra};

    let p = Point::new([1, 2, 3, 4, 5]);
    assert_eq!(p.to_nalgebra()[4], 5);
    assert_eq!(Point::from_nalgebra(p.to_nalgebra()), p);

    let m = Matrix::from_rows([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
    let v = Vector::new([1.0, -1.0, 2.0]);
    assert_eq!(m.to_nalgebra() * v.to_nalgebra(), (m * v).to_nalgebra());
    assert_eq!(Matrix::from_nalgebra(m.to_nalgebra()), m);
    assert_eq!(Vector::from_nalgebra(v.to_nalgebra()), v);
}

#[cfg(feature = "geo-types")]
#[test]
fn geo_types_shapes() {
    use geo_types::{Geometry as G, coord, polygon};
    use geom_core::{Aabb, Area, Error, Geometry, Point, Polygon, Segment, Triangle};
    use geom_io::geo_types::{FromGeoTypes, ToGeoTypes};

    let (a, b, c) = (
        Point::new([0.0, 0.0]),
        Point::new([4.0, 0.0]),
        Point::new([0.0, 3.0]),
    );
    let segment = Segment::new(a, c);
    assert_eq!(Segment::from_geo_types(segment.to_geo_types()), Ok(segment));
    let aabb = Aabb::from_corners(b, c);
    assert_eq!(Aabb::from_geo_types(aabb.to_geo_types()), Ok(aabb));
    let triangle = Triangle::new(a, b, c);
    assert_eq!(
        Triangle::from_geo_types(triangle.to_geo_types()),
        Ok(triangle)
    );

    for (theirs, area) in [
        (G::from(aabb.to_geo_types()), 12.0),
        (G::from(triangle.to_geo_types()), 6.0),
        (G::from(segment.to_geo_types()), 0.0),
    ] {
        assert_eq!(Geometry::from_geo_types(theirs).unwrap().area(), area);
    }

    // Shapes that `geo-types` accepts although they are not valid.
    let too_few = |required, actual| Some(Error::TooFewPoints { required, actual });
    let one = geo_types::LineString::new(vec![coord! {x: 1.0, y: 1.0}]);
    assert_eq!(
        Geometry::from_geo_types(G::from(one.clone())).err(),
        too_few(2, 1)
    );
    let flat = geo_types::Polygon::new(one, vec![]);
    assert_eq!(Polygon::from_geo_types(flat).err(), too_few(4, 1));
    let hollow =
        polygon!(exterior: [], interiors: [[(x: 0.0, y: 0.0), (x: 1.0, y: 0.0), (x: 0.0, y: 1.0)]]);
    assert_eq!(Polygon::from_geo_types(hollow).err(), too_few(4, 0));
}

/// `geo-types` calculates with the coordinates to put corners in order.
#[cfg(feature = "geo-types")]
#[test]
fn geo_types_triangles() {
    use geom_core::{Error, Geometry, Point, Triangle};
    use geom_io::geo_types::{FromGeoTypes, ToGeoTypes};

    let unsigned = [[0_u32, 0], [0, 1], [1, 0]].map(Point::new);
    let theirs = Triangle { points: unsigned }.to_geo_types();
    assert_eq!(
        theirs.to_array().map(|c| [c.x, c.y]),
        [[1, 0], [0, 1], [0, 0]]
    );
    let large = [[i64::MIN, 0], [i64::MAX, 0], [0, i64::MAX]].map(Point::new);
    let theirs = Triangle { points: large }.to_geo_types();
    assert_eq!(
        Triangle::from_geo_types(theirs),
        Ok(Triangle { points: large })
    );

    // The ring around a triangle or a box is closed only if its first point is a number.
    let nan = Point::new([f64::NAN, 0.0]);
    let others = [[1.0, 0.0], [0.0, 1.0]].map(Point::new);
    let triangle = Triangle::new(nan, others[0], others[1]).to_geo_types();
    let rect = geom_core::Aabb::from_corners(nan, others[0]).to_geo_types();
    for theirs in [geo_types::Geometry::from(triangle), rect.into()] {
        assert_eq!(Geometry::from_geo_types(theirs), Err(Error::RingNotClosed));
    }
}
