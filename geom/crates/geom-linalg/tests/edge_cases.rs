// SPDX-License-Identifier: MIT OR Apache-2.0
//! Known values, degenerate and extreme inputs.
#![cfg(feature = "std")]
#![allow(clippy::float_cmp, clippy::std_instead_of_core, clippy::unwrap_used)] // Test code.

use std::f64::consts::{FRAC_PI_2, PI};

use geom_linalg::{
    Affine, Affine3, Matrix, Matrix2, Matrix3, Normal3, Point, Point2, Point3, Projective2,
    Projective3, Quaternion, Transform, UnitQuaternion, UnitVector, Vector, Vector2, Vector3,
};

const NAN: f64 = f64::NAN;

#[test]
fn sizes_are_those_of_the_coordinates() {
    const fn is_copy<T: Copy>() {}
    is_copy::<Vector3<f64>>();
    assert_eq!(size_of::<Vector3<f64>>(), 24);
    assert_eq!(size_of::<Point3<f64>>(), 24);
    assert_eq!(size_of::<Normal3<f64>>(), 24);
    assert_eq!(size_of::<Matrix3<f64>>(), 72);
    assert_eq!(size_of::<Affine3<f64>>(), 96);
    assert_eq!(size_of::<UnitQuaternion<f64>>(), 32);
}

#[test]
fn vectors() {
    let (x, y) = (Vector::new([1, 0, 0]), Vector::new([0, 1, 0]));
    assert_eq!(x.cross(y), Vector::new([0, 0, 1]));
    assert_eq!(Vector::new([1, 0]).perp(), Vector::new([0, 1]));
    assert_eq!(Vector::new([1, 0]).perp_dot(Vector::new([0, 1])), 1);
    assert_eq!(2 * Vector::new([1, 2]), Vector::new([1, 2]) * 2);
    assert_eq!(Vector::new([3.0, 4.0]).norm(), 5.0);
    assert_eq!(UnitVector::<f64, 3>::axis(3), None);
}

#[test]
fn norms_do_not_overflow_or_underflow() {
    for scale in [1e300, 1e-300, f64::MIN_POSITIVE / 1024.0] {
        let v = Vector::new([3.0 * scale, 4.0 * scale]);
        assert!((v.norm() / (5.0 * scale) - 1.0).abs() < 1e-12, "{scale:e}");
        let unit = v.normalize().unwrap().into_vector();
        assert!((unit - Vector::new([0.6, 0.8])).norm() < 1e-12, "{scale:e}");
    }
}

#[test]
fn only_vectors_with_a_direction_are_normalized() {
    for v in [[0.0, 0.0], [NAN, 1.0], [f64::INFINITY, 1.0]] {
        assert_eq!(Vector::new(v).normalize(), None, "{v:?}");
    }
    assert!(Vector::new([NAN, 1.0]).norm().is_nan());
}

#[test]
fn points() {
    let (a, b) = (Point2::new([1.0, 2.0]), Point2::new([5.0, 4.0]));
    assert_eq!(b - a, Vector2::new([4.0, 2.0]));
    assert_eq!(a + (b - a), b);
    assert_eq!(a.midpoint(b), Point2::new([3.0, 3.0]));
    assert_eq!(a.lerp(b, 0.0), a);
    assert_eq!(a.lerp(b, 1.0), b);
    let far = Point2::new([f64::MAX, -f64::MAX]);
    assert_eq!(far.midpoint(far), far);
}

#[test]
fn determinants() {
    assert_eq!(
        Matrix::from_rows([[1, 2], [3, 4]])
            .map(f64::from)
            .determinant(),
        -2.0
    );
    let m = Matrix::from_rows([[2.0, 0.0, 1.0], [1.0, 3.0, 2.0], [1.0, 1.0, 1.0]]);
    assert_eq!(m.determinant(), 0.0);
    // A permutation of three rows out of four is even, of two is odd.
    let axes = Matrix::<f64, 4, 4>::identity();
    let permuted = |p: [usize; 4]| Matrix::from_columns(p.map(|i| axes.column(i).to_array()));
    assert_eq!(permuted([1, 2, 0, 3]).determinant(), 1.0);
    assert_eq!(permuted([1, 0, 2, 3]).determinant(), -1.0);
}

#[test]
fn singular_matrices_have_no_inverse() {
    let zero = Matrix3::<f64>::zero();
    assert_eq!(zero.inverse(), None);
    assert_eq!(zero.lu().solve(Vector::zero()), None);
    // Singular up to the rounding of 0.1, 0.2 and so on.
    let m = Matrix::from_rows([[0.1, 0.2, 0.3], [0.4, 0.5, 0.6], [0.7, 0.8, 0.9]]);
    assert_eq!(m.inverse(), None);
    assert_eq!((Matrix3::identity() * NAN).inverse(), None);
}

#[test]
fn inverse_does_not_depend_on_units() {
    // Axes in different units: poorly conditioned in appearance only.
    let m = Matrix::from_diagonal(Vector::new([1e-150, 1.0, 1e150]));
    let inverse = Matrix::from_diagonal(Vector::new([1.0 / 1e-150, 1.0, 1.0 / 1e150]));
    assert_eq!(m.inverse(), Some(inverse));
}

#[test]
fn svd_of_singular_matrices() {
    let rank_one = Matrix::from_rows([[1.0, 2.0, 3.0], [2.0, 4.0, 6.0], [3.0, 6.0, 9.0]]);
    for m in [
        Matrix3::zero(),
        rank_one,
        rank_one * 1e-200,
        rank_one * 1e200,
    ] {
        let svd = m.svd().unwrap();
        let sigma = Matrix::from_diagonal(svd.values);
        let error = (svd.u * sigma * svd.v.transpose() - m).max_norm();
        assert!(error <= 1e-14 * m.max_norm());
        for orthogonal in [svd.u, svd.v] {
            let error = orthogonal.transpose() * orthogonal - Matrix::identity();
            assert!(error.max_norm() < 1e-14, "{m:?}");
        }
        assert!(svd.condition_number() > 1e15);
    }
    assert_eq!(
        Matrix2::<f64>::identity().svd().unwrap().condition_number(),
        1.0
    );
    assert_eq!((rank_one * NAN).svd(), None);
}

#[test]
fn eigenvalues() {
    // Only the upper triangle is read.
    for ignored in [1.0, 99.0, 1e100, NAN] {
        let m = Matrix::from_rows([[2.0, 1.0], [ignored, 2.0]]);
        let eigen = m.symmetric_eigen().unwrap();
        assert!((eigen.values - Vector::new([3.0, 1.0])).norm() < 1e-14);
    }
    assert_eq!(
        Matrix::from_rows([[2.0, NAN], [1.0, 2.0]]).symmetric_eigen(),
        None
    );
    let zero = Matrix3::<f64>::zero().symmetric_eigen().unwrap();
    assert_eq!(
        (zero.values, zero.vectors),
        (Vector::zero(), Matrix::identity())
    );
}

#[test]
fn dependent_columns_have_no_least_squares_solution() {
    let m = Matrix::from_columns([[1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]);
    assert_eq!(
        m.qr().solve_least_squares(Vector::new([1.0, 1.0, 1.0])),
        None
    );
    // Not aligned with an axis: rounding leaves a tiny pivot instead of zero.
    for scale in [1e-100, 1.0, 1e100] {
        let m = Matrix::from_rows([[1.0, 1.0], [2.0, 2.0]]) * scale;
        assert_eq!(m.qr().solve_least_squares(Vector::new([1.0, 0.0])), None);
    }
    // Columns in different units are not dependent.
    let m = Matrix::from_rows([[1.0, 0.0], [1.0, 1e-30]]);
    let x = m.qr().solve_least_squares(Vector::new([1.0, 2.0])).unwrap();
    assert!((x - Vector::new([1.0, 1e30])).norm() < 1e16);
}

#[test]
fn quaternion_units() {
    let i = Quaternion::new(0, 1, 0, 0);
    let j = Quaternion::new(0, 0, 1, 0);
    let k = Quaternion::new(0, 0, 0, 1);
    assert_eq!(i * j, k);
    assert_eq!(j * i, -k);
    assert_eq!(i * i, Quaternion::new(-1, 0, 0, 0));
    assert_eq!(Quaternion::<f64>::new(0.0, 0.0, 0.0, 0.0).normalize(), None);
}

#[test]
fn special_rotations() {
    let z = UnitVector::axis(2).unwrap();
    let quarter = UnitQuaternion::from_axis_angle(z, FRAC_PI_2).unwrap();
    let (x, y) = (Vector3::new([1.0, 0.0, 0.0]), Vector3::new([0.0, 1.0, 0.0]));
    assert!((quarter.rotate(x) - y).norm() < 1e-15);
    assert_eq!(UnitQuaternion::<f64>::identity().to_axis_angle(), None);
    // Three quarters of a turn are one quarter around the opposite axis.
    let (axis, angle) = UnitQuaternion::from_axis_angle(z, 1.5 * PI)
        .unwrap()
        .to_axis_angle()
        .unwrap();
    assert!((angle - FRAC_PI_2).abs() < 1e-15);
    assert_eq!(axis, -z);
    // Half turns: the trace of the matrix is the smallest possible.
    for i in 0..3 {
        let half = UnitQuaternion::from_axis_angle(UnitVector::axis(i).unwrap(), PI).unwrap();
        let back = UnitQuaternion::from_matrix(&half.to_matrix()).unwrap();
        assert!((back.into_quaternion().dot(half.into_quaternion()).abs() - 1.0).abs() < 1e-15);
    }
}

#[test]
fn only_rotation_matrices_become_rotations() {
    let mirror = Matrix::from_diagonal(Vector::new([1.0, 1.0, -1.0]));
    for m in [
        mirror,
        Matrix3::identity() * 2.0,
        Matrix3::zero(),
        Matrix3::identity() * NAN,
    ] {
        assert_eq!(UnitQuaternion::from_matrix(&m), None, "{m:?}");
    }
}

#[test]
fn rotation_around_a_center() {
    let center = Point::new([2.0, 1.0]);
    let f = Affine::rotation(FRAC_PI_2).around(center);
    assert!(f.apply_point(center).distance(center) < 1e-15);
    assert!(
        f.apply_point(Point::new([3.0, 1.0]))
            .distance(Point::new([2.0, 2.0]))
            < 1e-15
    );
}

#[test]
fn translations_move_points_only() {
    let f = Affine::from_translation(Vector::new([1, 2]));
    assert_eq!(f.apply_point(Point::new([0, 0])), Point::new([1, 2]));
    assert_eq!(f.apply_vector(Vector::new([5, 5])), Vector::new([5, 5]));
}

/// The example of ADR-003: f(x) = x / (x + 1), on both axes.
#[test]
fn projective_transforms_stretch_vectors_by_place() {
    let m = Matrix::from_rows([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 1.0]]);
    let f = Projective2::from_matrix(m);
    let x = Vector::new([1.0, 0.0]);
    assert_eq!(f.apply_vector_at(Point::origin(), x), Some(x));
    assert_eq!(f.apply_vector_at(Point::new([1.0, 0.0]), x), Some(x * 0.25));
    // x = −1 goes to infinity.
    let horizon = Point::new([-1.0, 5.0]);
    assert_eq!(f.apply_point(horizon), None);
    assert_eq!(f.apply_vector_at(horizon, x), None);
    // An overflow of the divisor must not give zero.
    let m = Matrix::from_rows([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1e308, 0.0, 1.0]]);
    let far = Point::new([10.0, 0.0]);
    assert_eq!(Projective2::from_matrix(m).apply_point(far), None);
}

#[test]
fn affine_is_a_projective_transform() {
    let f = Affine::new(
        Matrix::from_diagonal(Vector::new([2.0, 3.0, 4.0])),
        Vector::new([1.0; 3]),
    );
    let p = Point::new([1.0, 2.0, 3.0]);
    let images = |f: &dyn Transform<f64, 3>| f.apply_point(p);
    assert_eq!(images(&f), Some(Point::new([3.0, 7.0, 13.0])));
    assert_eq!(images(&Projective3::from(f)), images(&f));
}

#[test]
fn single_precision() {
    let m = Matrix::from_rows([[4.0_f32, 1.0, 0.5], [1.0, 3.0, 0.2], [0.5, 0.2, 2.0]]);
    let identity = Matrix3::identity();
    assert!((m * m.inverse().unwrap() - identity).max_norm() < 1e-6);
    let eigen = m.symmetric_eigen().unwrap();
    let svd = m.svd().unwrap();
    assert!((eigen.values - svd.values).max_norm() < 1e-5);
    assert!((m.qr().q.transpose() * m.qr().q - identity).max_norm() < 1e-6);
}

#[test]
fn lu_that_overflows_has_no_solution() {
    // The elimination computes 1e308 + 1e308.
    let m = Matrix::from_rows([[1e308, 1e308], [-1e308, 1e308]]);
    assert_eq!(m.lu().solve(Vector::new([1.0, 0.0])), None);
    assert_eq!(m.inverse(), None);
    assert_eq!(Matrix::from_rows([[f64::INFINITY]]).inverse(), None);
}

#[test]
fn qr_of_huge_matrices() {
    for (a, b) in [(8e307, 6e307), (7e307, 7e307)] {
        let m = Matrix::from_rows([[a, -b], [b, a]]);
        let qr = m.qr();
        assert_eq!(qr.r[(1, 0)], 0.0);
        assert!((qr.q * qr.r - m).max_norm() < 1e-14 * a);
    }
}

#[test]
fn determinants_do_not_overflow_on_the_way() {
    let (big, small) = (1e200, 1e-200);
    let det3 = |d: [f64; 3]| Matrix::from_diagonal(Vector::new(d)).determinant();
    let det4 = |d: [f64; 4]| Matrix::from_diagonal(Vector::new(d)).determinant();
    let close = |a: f64, b: f64| (a / b - 1.0).abs() < 1e-14;
    for k in 0..3 {
        let (mut up, mut down) = ([big; 3], [small; 3]);
        (up[k], down[k]) = (small, big);
        assert!(close(det3(up), big) && close(det3(down), small));
    }
    assert!(close(det4([big, big, small, small]), 1.0));
    assert!(close(det4([small, -small, big, big]), -1.0));
    assert_eq!(det3([big, 0.0, big]), 0.0);
}

#[test]
fn extrapolation_between_equal_points_does_not_move() {
    let p = Point2::new([1e308, -1e308]);
    for t in [-5.0, 0.0, 0.5, 1.0, 2.0] {
        assert!((p.lerp(p, t) - p).norm() <= 1e293);
    }
    let (a, b) = (Point2::new([1.0, 2.0]), Point2::new([5.0, 4.0]));
    assert_eq!(a.lerp(b, 2.0), Point2::new([9.0, 6.0]));
    assert_eq!(a.lerp(b, -1.0), Point2::new([-3.0, 0.0]));
}

#[test]
fn rotations_of_huge_vectors() {
    let half_turn = Quaternion::new(0.0, 0.0, 0.0, 1.0).normalize().unwrap();
    let v = Vector3::new([1e308, 0.0, 0.0]);
    assert_eq!(half_turn.rotate(v), -v);
}

#[test]
fn angles_must_be_finite() {
    let z = UnitVector::axis(2).unwrap();
    for angle in [NAN, f64::INFINITY] {
        assert_eq!(UnitQuaternion::from_axis_angle(z, angle), None);
    }
}

#[test]
fn normals_with_a_huge_inverse() {
    let a = 1.0 / 1.7e308;
    let f = Affine::from_linear(Matrix::from_rows([[a, -a], [0.0, a]]));
    let normal = Vector::new([1.0, 1.0]).normalize().unwrap();
    let expected = Vector::new([1.0, 2.0]) / 5_f64.sqrt();
    assert!((f.apply_normal(normal).unwrap().into_vector() - expected).norm() < 1e-14);
}

#[test]
fn zero_divisor_in_dimension_zero() {
    let f = geom_linalg::Projective::<f64, 0, 1>::from_matrix(Matrix::zero());
    assert_eq!(f.apply_point(Point::new([])), None);
}
