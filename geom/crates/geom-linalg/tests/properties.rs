// SPDX-License-Identifier: MIT OR Apache-2.0
//! Properties on random inputs, with `nalgebra` as a reference.
//!
//! `GEOM_LINALG_CASES` sets the number of cases per property and per dimension. The exit
//! criterion of J2 is 10⁵:
//!
//! GEOM_LINALG_CASES=100000 cargo test --release -p geom-linalg --test properties
//!
//! Errors are divided by the condition number where the problem itself amplifies rounding:
//! for a condition number of 10⁶, even the best possible inverse has errors near 10⁻¹⁰.
#![cfg(feature = "std")]
#![allow(
    clippy::cast_precision_loss,
    clippy::expect_used,
    clippy::std_instead_of_core,
    clippy::unwrap_used
)] // Test code.

use std::array;
use std::f64::consts::PI;

use geom_linalg::{
    Affine, Affine3, Matrix, Matrix3, Point, Point3, Projective, Quaternion, UnitQuaternion,
    UnitVector3, Vector, Vector3,
};
use nalgebra::DMatrix;

/// Largest error accepted, relative to the size of the operands.
const TOLERANCE: f64 = 1e-12;
/// Same, for errors divided by the condition number.
const CONDITIONED_TOLERANCE: f64 = 1e-14;
const MAX_CONDITION: f64 = 1e6;

fn cases() -> u32 {
    std::env::var("GEOM_LINALG_CASES").map_or(2000, |n| n.parse().expect("a number of cases"))
}

/// `SplitMix64`: the same cases on each run and each machine.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Between −1 and 1.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1_u64 << 52) as f64 - 1.0
    }

    fn vector<const N: usize>(&mut self) -> Vector<f64, N> {
        Vector::new(array::from_fn(|_| self.unit()))
    }

    fn rectangular<const R: usize, const C: usize>(&mut self) -> Matrix<f64, R, C> {
        Matrix::from_fn(|_, _| self.unit())
    }

    /// Square matrix of any size of elements, and its condition number, below 10⁶. Half of
    /// them are nearly singular.
    fn matrix<const N: usize>(&mut self) -> (Matrix<f64, N, N>, f64) {
        loop {
            let mut m = self.rectangular::<N, N>();
            if self.unit() > 0.0 {
                // The last column is nearly a combination of the others.
                let gap = 10_f64.powf(3.0 * self.unit() - 3.0);
                let noise = m.column(N - 1) * gap;
                let combination: Vector<f64, N> =
                    (0..N - 1).map(|c| m.column(c) * self.unit()).sum();
                for r in 0..N {
                    m[(r, N - 1)] = combination[r] + noise[r];
                }
            }
            let m = m * 10_f64.powf(5.0 * self.unit());
            let condition = condition(&m);
            if condition < MAX_CONDITION {
                return (m, condition);
            }
        }
    }

    fn rotation(&mut self) -> UnitQuaternion<f64> {
        loop {
            let [w, x, y, z] = self.vector::<4>().to_array();
            let q = Quaternion::new(w, x, y, z);
            if q.norm() > 0.1 {
                return q.normalize().unwrap();
            }
        }
    }

    fn axis(&mut self) -> UnitVector3<f64> {
        loop {
            let v = self.vector();
            if v.norm() > 0.1 {
                return v.normalize().unwrap();
            }
        }
    }
}

fn reference<const R: usize, const C: usize>(m: &Matrix<f64, R, C>) -> DMatrix<f64> {
    DMatrix::from_fn(R, C, |r, c| m[(r, c)])
}

/// Singular values from the largest to the smallest, according to `nalgebra`.
fn reference_singular_values<const N: usize>(m: &Matrix<f64, N, N>) -> Vector<f64, N> {
    let values = reference(m).singular_values();
    let mut values: [f64; N] = array::from_fn(|i| values[i]);
    values.sort_by(|a, b| b.total_cmp(a));
    Vector::new(values)
}

fn condition<const N: usize>(m: &Matrix<f64, N, N>) -> f64 {
    let values = reference_singular_values(m);
    values[0] / values[N - 1]
}

fn distance<const R: usize, const C: usize>(a: &Matrix<f64, R, C>, b: &Matrix<f64, R, C>) -> f64 {
    let difference = *a - *b;
    if difference.is_finite() {
        difference.max_norm()
    } else {
        f64::INFINITY
    }
}

fn orthogonality_error<const N: usize>(m: &Matrix<f64, N, N>) -> f64 {
    distance(&(m.transpose() * *m), &Matrix::identity())
}

/// Largest error seen for a property.
struct Worst {
    name: &'static str,
    error: f64,
    tolerance: f64,
}

impl Worst {
    const fn new(name: &'static str, tolerance: f64) -> Self {
        Self {
            name,
            error: 0.0,
            tolerance,
        }
    }

    fn add(&mut self, error: f64) {
        // `max` would ignore NaN.
        self.error = if error.is_nan() {
            f64::INFINITY
        } else {
            self.error.max(error)
        };
    }
}

impl Drop for Worst {
    fn drop(&mut self) {
        let Self {
            name,
            error,
            tolerance,
        } = self;
        println!("{name}: {error:.1e}");
        if !std::thread::panicking() {
            assert!(*error <= *tolerance, "{name}: {error:e} > {tolerance:e}");
        }
    }
}

/// One test per dimension.
macro_rules! for_dimensions {
    ($($test:ident: $property:ident $n:literal;)*) => {$(
        #[test]
        fn $test() {
            $property::<$n>();
        }
    )*};
}

for_dimensions! {
    products_2: products 2;
    products_3: products 3;
    products_4: products 4;
    products_6: products 6;
    inverses_2: inverses 2;
    inverses_3: inverses 3;
    inverses_4: inverses 4;
    inverses_6: inverses 6;
    decompositions_2: decompositions 2;
    decompositions_3: decompositions 3;
    decompositions_4: decompositions 4;
    decompositions_6: decompositions 6;
    affine_transforms_2: affine_transforms 2;
    affine_transforms_3: affine_transforms 3;
}

fn products<const N: usize>() {
    let mut rng = Rng(1);
    let mut reference_error = Worst::new("product against nalgebra", TOLERANCE);
    let mut associativity = Worst::new("(AB)C = A(BC)", TOLERANCE);
    for _ in 0..cases() {
        let ((a, _), (b, _), (c, _)) = (rng.matrix::<N>(), rng.matrix::<N>(), rng.matrix::<N>());
        let product = reference(&a) * reference(&b);
        let product = Matrix::<f64, N, N>::from_fn(|r, c| product[(r, c)]);
        let size = a.max_norm() * b.max_norm();
        reference_error.add(distance(&(a * b), &product) / size);
        associativity.add(distance(&((a * b) * c), &(a * (b * c))) / (size * c.max_norm()));
    }
}

fn inverses<const N: usize>() {
    let mut rng = Rng(2);
    let mut inverse = Worst::new("A A⁻¹ = I, by condition", CONDITIONED_TOLERANCE);
    let mut well_conditioned = Worst::new("A A⁻¹ = I, condition < 100", TOLERANCE);
    let mut solution = Worst::new("A x = b", TOLERANCE);
    let mut product = Worst::new(
        "det(AB) = det(A) det(B), by condition",
        CONDITIONED_TOLERANCE,
    );
    let mut reference_error =
        Worst::new("det against nalgebra, by condition", CONDITIONED_TOLERANCE);
    for _ in 0..cases() {
        let ((a, condition_a), (b, condition_b)) = (rng.matrix::<N>(), rng.matrix::<N>());
        let residual = distance(&(a * a.inverse().unwrap()), &Matrix::identity());
        inverse.add(residual / condition_a);
        if condition_a < 100.0 {
            well_conditioned.add(residual);
        }

        let v = rng.vector();
        let x = a.lu().solve(v).unwrap();
        solution.add((a * x - v).norm() / (a.max_norm() * x.norm()));

        let (det_a, det_b) = (a.determinant(), b.determinant());
        let expected = det_a * det_b;
        let error = ((a * b).determinant() - expected) / expected;
        product.add(error.abs() / (condition_a * condition_b));
        let error = (reference(&a).determinant() - det_a) / det_a;
        reference_error.add(error.abs() / condition_a);
    }
}

fn decompositions<const N: usize>() {
    let mut rng = Rng(3);
    let mut qr_product = Worst::new("A = QR", TOLERANCE);
    let mut qr_orthogonal = Worst::new("QᵀQ = I", TOLERANCE);
    let mut svd_product = Worst::new("A = UΣVᵀ", TOLERANCE);
    let mut svd_orthogonal = Worst::new("UᵀU = VᵀV = I", TOLERANCE);
    let mut svd_values = Worst::new("singular values against nalgebra", TOLERANCE);
    let mut eigen_product = Worst::new("S = VΛVᵀ", TOLERANCE);
    let mut eigen_orthogonal = Worst::new("eigenvectors: VᵀV = I", TOLERANCE);
    let mut eigen_values = Worst::new("eigenvalues against nalgebra", TOLERANCE);
    for _ in 0..cases() {
        let (a, _) = rng.matrix::<N>();
        let size = a.max_norm();

        let qr = a.qr();
        qr_product.add(distance(&(qr.q * qr.r), &a) / size);
        qr_orthogonal.add(orthogonality_error(&qr.q));

        let svd = a.svd().unwrap();
        let sigma = Matrix::from_diagonal(svd.values);
        svd_product.add(distance(&(svd.u * sigma * svd.v.transpose()), &a) / size);
        svd_orthogonal.add(orthogonality_error(&svd.u).max(orthogonality_error(&svd.v)));
        svd_values.add((svd.values - reference_singular_values(&a)).max_norm() / size);

        let s = a + a.transpose();
        let size = s.max_norm();
        let eigen = s.symmetric_eigen().unwrap();
        let (vectors, lambda) = (eigen.vectors, Matrix::from_diagonal(eigen.values));
        eigen_product.add(distance(&(vectors * lambda * vectors.transpose()), &s) / size);
        eigen_orthogonal.add(orthogonality_error(&vectors));
        let expected = reference(&s).symmetric_eigenvalues();
        let mut expected: [f64; N] = array::from_fn(|i| expected[i]);
        expected.sort_by(|a, b| b.total_cmp(a));
        eigen_values.add((eigen.values - Vector::new(expected)).max_norm() / size);
    }
}

#[test]
fn least_squares() {
    let mut rng = Rng(4);
    let mut product = Worst::new("A = QR, rectangular", TOLERANCE);
    let mut residual = Worst::new("Aᵀ(Ax − b) = 0", TOLERANCE);
    for _ in 0..cases() {
        let a = rng.rectangular::<5, 3>();
        let b = rng.vector();
        let qr = a.qr();
        product.add(distance(&(qr.q * qr.r), &a));
        // The residual of the best solution is perpendicular to the columns.
        let x = qr.solve_least_squares(b).unwrap();
        residual.add((a.transpose() * (a * x - b)).max_norm() / x.norm().max(1.0));
        let wide = a.transpose();
        let qr = wide.qr();
        product.add(distance(&(qr.q * qr.r), &wide));
    }
}

fn affine_transforms<const N: usize>() {
    let mut rng = Rng(5);
    let mut composition = Worst::new("(fg)(p) = f(g(p))", TOLERANCE);
    let mut inverse = Worst::new("f⁻¹(f(p)) = p, by condition", CONDITIONED_TOLERANCE);
    for _ in 0..cases() {
        let (linear, condition) = rng.matrix::<N>();
        let size = linear.max_norm();
        let f = Affine::new(linear, rng.vector() * size);
        let g = Affine::new(rng.rectangular(), rng.vector());
        let p = Point::new(rng.vector().to_array());
        composition.add(
            (f * g)
                .apply_point(p)
                .distance(f.apply_point(g.apply_point(p)))
                / size,
        );
        let back = f.inverse().unwrap().apply_point(f.apply_point(p));
        inverse.add(back.distance(p) / condition);
    }
}

fn reference_rotation(q: UnitQuaternion<f64>) -> nalgebra::UnitQuaternion<f64> {
    let q = q.into_quaternion();
    nalgebra::UnitQuaternion::new_unchecked(nalgebra::Quaternion::new(q.w, q.x, q.y, q.z))
}

/// Distance between rotations: q and −q are the same.
fn rotation_distance(p: UnitQuaternion<f64>, q: UnitQuaternion<f64>) -> f64 {
    let (p, q) = (p.into_quaternion(), q.into_quaternion());
    (p - q).norm().min((p + q).norm())
}

#[test]
fn rotations() {
    let mut rng = Rng(6);
    let mut norms = Worst::new("rotations keep lengths", TOLERANCE);
    let mut distances = Worst::new("rotations keep distances", TOLERANCE);
    let mut matrices = Worst::new("matrix of a rotation", TOLERANCE);
    let mut matrix_back = Worst::new("rotation → matrix → rotation", TOLERANCE);
    let mut composition = Worst::new("(pq)(v) = p(q(v))", TOLERANCE);
    let mut references = Worst::new("rotations against nalgebra", TOLERANCE);
    let mut axis_back = Worst::new("axis and angle → rotation → axis and angle", TOLERANCE);
    for _ in 0..cases() {
        let (p, q) = (rng.rotation(), rng.rotation());
        let (v, w) = (rng.vector::<3>(), rng.vector::<3>());
        norms.add((q.rotate(v).norm() - v.norm()).abs());
        let f = Affine3::from(q);
        let (a, b) = (Point3::new(v.to_array()), Point3::new(w.to_array()));
        distances.add((f.apply_point(a).distance(f.apply_point(b)) - a.distance(b)).abs());

        let m = q.to_matrix();
        matrices.add(orthogonality_error(&m).max((m.determinant() - 1.0).abs()));
        matrices.add((m * v - q.rotate(v)).norm());
        matrix_back.add(rotation_distance(
            UnitQuaternion::from_matrix(&m).unwrap(),
            q,
        ));
        composition.add(((p * q).rotate(v) - p.rotate(q.rotate(v))).norm());

        let expected = reference_rotation(p) * reference_rotation(q);
        let expected = expected * nalgebra::Vector3::from(v.to_array());
        references.add(((p * q).rotate(v) - Vector::new(expected.into())).norm());

        let (axis, angle) = (rng.axis(), PI * rng.unit().abs());
        let turn = UnitQuaternion::from_axis_angle(axis, angle).unwrap();
        let expected = nalgebra::UnitQuaternion::from_axis_angle(
            &nalgebra::Unit::new_unchecked(axis.into_vector().to_array().into()),
            angle,
        );
        let expected = expected * nalgebra::Vector3::from(v.to_array());
        references.add((turn.rotate(v) - Vector::new(expected.into())).norm());
        let (axis_2, angle_2) = turn.to_axis_angle().unwrap();
        // The axis is less and less defined as the angle goes to zero or the angle to π.
        axis_back.add((angle_2 - angle).abs());
        axis_back.add((axis_2.into_vector() - axis.into_vector()).norm() * angle.sin());
    }
}

#[test]
fn slerp_has_constant_speed() {
    let mut rng = Rng(7);
    let mut length = Worst::new("slerp: length", TOLERANCE);
    let mut references = Worst::new("slerp: angle proportional to t", TOLERANCE);
    for _ in 0..cases() {
        let start = rng.rotation();
        // All sizes of angles, down to nearly equal rotations.
        let angle = 3.0 * 10_f64.powf(10.0 * rng.unit() - 10.0);
        let (axis, t) = (rng.axis(), rng.unit().abs());
        let turn = |angle| UnitQuaternion::from_axis_angle(axis, angle).unwrap() * start;
        let middle = start.slerp(turn(angle), t);
        references.add(rotation_distance(middle, turn(t * angle)));
        // The other sign is the same rotation.
        let opposite = (-turn(angle).into_quaternion()).normalize().unwrap();
        references.add(rotation_distance(start.slerp(opposite, t), turn(t * angle)));
        length.add((middle.into_quaternion().norm() - 1.0).abs());
    }
}

#[test]
fn length_stays_one_after_many_products() {
    let mut rng = Rng(8);
    let mut length = Worst::new("length after many products", TOLERANCE);
    let step = rng.rotation();
    let mut q = rng.rotation();
    for _ in 0..1_000_000 {
        q = q * step;
        length.add((q.into_quaternion().norm() - 1.0).abs());
    }
}

#[test]
fn projective_transforms() {
    let mut rng = Rng(9);
    let mut inverse = Worst::new("f⁻¹(f(p)) = p", 1e-9);
    let mut composition = Worst::new("(fg)(p) = f(g(p))", 1e-9);
    let mut differential = Worst::new("differential against finite differences", 1e-4);
    for _ in 0..cases() {
        // Near the identity, so that the points stay far from infinity.
        let mut near_identity = || -> Projective<f64, 3, 4> {
            Projective::from_matrix(Matrix::identity() + rng.rectangular() * 0.15)
        };
        let (f, g) = (near_identity(), near_identity());
        let p = Point3::new(rng.vector().to_array());
        let image = f.apply_point(p).unwrap();
        inverse.add(f.inverse().unwrap().apply_point(image).unwrap().distance(p));
        let there = g.apply_point(p).unwrap();
        if there.to_vector().norm() < 3.0 && f.matrix().row(3)[3] > 0.0 {
            let (Some(a), Some(b)) = ((f * g).apply_point(p), f.apply_point(there)) else {
                panic!("the points are far from infinity");
            };
            let size = 1.0 + a.to_vector().norm();
            composition.add(a.distance(b) / (size * size));
        }

        let v: Vector3<f64> = rng.vector();
        let h = 1e-6;
        let (ahead, behind) = (f.apply_point(p + v * h), f.apply_point(p - v * h));
        let expected = (ahead.unwrap() - behind.unwrap()) / (2.0 * h);
        let actual = f.apply_vector_at(p, v).unwrap();
        differential.add((actual - expected).norm() / (1.0 + expected.norm()));
    }
}

#[test]
fn normals_stay_perpendicular() {
    let mut rng = Rng(10);
    let mut error = Worst::new("normals, by condition", CONDITIONED_TOLERANCE);
    for _ in 0..cases() {
        let (linear, condition) = rng.matrix::<3>();
        let f = Affine::from_linear(linear);
        let normal = rng.axis();
        let Some(tangent) = normal.into_vector().cross(rng.vector()).normalize() else {
            continue;
        };
        let image = f.apply_vector(tangent.into_vector()).normalize().unwrap();
        error.add(
            f.apply_normal(normal)
                .unwrap()
                .dot(image.into_vector())
                .abs()
                / condition,
        );
        // Same side of the surface.
        assert!(
            f.apply_normal(normal)
                .unwrap()
                .dot(f.apply_vector(normal.into_vector()))
                > 0.0
        );
    }
}

#[test]
fn identity_matrix_is_the_identity_rotation() {
    let q = UnitQuaternion::from_matrix(&Matrix3::<f64>::identity()).unwrap();
    assert_eq!(q, UnitQuaternion::identity());
}
