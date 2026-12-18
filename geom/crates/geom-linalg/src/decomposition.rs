// SPDX-License-Identifier: MIT OR Apache-2.0
//! Matrix decompositions, for the small fixed sizes of geometry.
//!
//! References: G. Golub, C. Van Loan, *Matrix Computations*, 4th edition: LU §3.4, QR §5.2,
//! Jacobi eigenvalues §8.5, one-sided Jacobi SVD §8.6.

use core::array;
use core::cmp::Ordering;

use geom_num::{Float, Real};

use crate::{Matrix, Vector};

/// Factors P A = L U, with partial pivoting. Obtained from [`Matrix::lu`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lu<T, const N: usize> {
    /// U on and above the diagonal, L below it (its diagonal of ones is not stored).
    factors: Matrix<T, N, N>,
    /// Row of A placed at each row of the factors.
    rows: [usize; N],
    odd_permutation: bool,
}

impl<T: Real, const N: usize> Lu<T, N> {
    pub(crate) fn new(mut m: Matrix<T, N, N>) -> Self {
        let mut rows: [usize; N] = array::from_fn(|i| i);
        let mut odd_permutation = false;
        for k in 0..N {
            let pivot = (k + 1..N).fold(k, |best, r| {
                if m[(r, k)].abs() > m[(best, k)].abs() {
                    r
                } else {
                    best
                }
            });
            if pivot != k {
                for c in 0..N {
                    (m[(k, c)], m[(pivot, c)]) = (m[(pivot, c)], m[(k, c)]);
                }
                rows.swap(k, pivot);
                odd_permutation = !odd_permutation;
            }
            if m[(k, k)] == T::zero() {
                continue; // Nothing to eliminate: the whole column is zero.
            }
            for r in k + 1..N {
                m[(r, k)] = m[(r, k)] / m[(k, k)];
                for c in k + 1..N {
                    m[(r, c)] = m[(r, c)] - m[(r, k)] * m[(k, c)];
                }
            }
        }
        Self {
            factors: m,
            rows,
            odd_permutation,
        }
    }

    /// Determinant of A.
    #[must_use]
    pub fn determinant(&self) -> T {
        let mut factors = self.factors.diagonal().to_array();
        let mut product = if self.odd_permutation {
            -T::one()
        } else {
            T::one()
        };
        // Multiplies large numbers by small ones first: a partial product only overflows or
        // underflows if the determinant does.
        for k in 0..N {
            let is_large = product.abs() >= T::one();
            let next = (k + 1..N).fold(k, |best, i| {
                if (factors[i].abs() < factors[best].abs()) == is_large {
                    i
                } else {
                    best
                }
            });
            factors.swap(k, next);
            product = product * factors[k];
        }
        product
    }

    /// Solution x of A x = b, or `None` if A is singular or not finite, or if a computation
    /// overflows.
    ///
    /// Only an exactly singular decomposition is detected: if A is nearly singular, the
    /// solution may be far from the exact one.
    #[must_use]
    pub fn solve(&self, b: Vector<T, N>) -> Option<Vector<T, N>> {
        let m = &self.factors;
        // Dividing by an infinite pivot would give a false zero.
        if !m.is_finite() {
            return None;
        }
        let mut x = Vector::new(self.rows.map(|r| b[r]));
        for r in 0..N {
            x[r] = (0..r).fold(x[r], |sum, c| sum - m[(r, c)] * x[c]);
        }
        for r in (0..N).rev() {
            x[r] = (r + 1..N).fold(x[r], |sum, c| sum - m[(r, c)] * x[c]) / m[(r, r)];
        }
        // A zero pivot gives an infinity or NaN, unless N is 0.
        x.is_finite().then_some(x)
    }

    /// Inverse of A, under the conditions of [`Lu::solve`]. Prefer [`Matrix::inverse`],
    /// which also rejects nearly singular matrices.
    #[must_use]
    pub fn inverse(&self) -> Option<Matrix<T, N, N>> {
        let mut inverse = Matrix::identity();
        for c in 0..N {
            let column = self.solve(inverse.column(c))?;
            for r in 0..N {
                inverse[(r, c)] = column[r];
            }
        }
        Some(inverse)
    }
}

/// Factors A = Q R: Q is orthogonal, R upper triangular. Obtained from [`Matrix::qr`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Qr<T, const R: usize, const C: usize> {
    /// Orthogonal factor.
    pub q: Matrix<T, R, R>,
    /// Upper triangular factor. The signs on its diagonal are arbitrary.
    pub r: Matrix<T, R, C>,
}

impl<T: Float, const R: usize, const C: usize> Matrix<T, R, C> {
    /// QR decomposition by Householder reflections.
    #[must_use]
    pub fn qr(&self) -> Qr<T, R, C> {
        // Elements of at most 1: neither the reflections nor their products overflow.
        let scale = scale_of(self);
        let mut r = self.map(|x| x / scale);
        let mut q_transposed = Matrix::<T, R, R>::identity();
        let two = T::one() + T::one();
        for k in 0..C.min(R.saturating_sub(1)) {
            // Reflection that brings the rest of column k onto the axis k.
            let mut v = r.column(k);
            for i in 0..k {
                v[i] = T::zero();
            }
            let length = v.norm();
            // Sign chosen to add and not subtract, which would lose digits.
            let image = if v[k] > T::zero() { -length } else { length };
            v[k] = v[k] - image;
            let Some(v) = v.normalize() else {
                continue; // Already zero.
            };
            let v = v.into_vector();
            reflect(&mut r, v, two);
            reflect(&mut q_transposed, v, two);
            r[(k, k)] = image;
            for i in k + 1..R {
                r[(i, k)] = T::zero();
            }
        }
        Qr {
            q: q_transposed.transpose(),
            r: r * scale,
        }
    }
}

/// Replaces M with (I − 2 v vᵀ) M.
fn reflect<T: Float, const R: usize, const C: usize>(
    m: &mut Matrix<T, R, C>,
    v: Vector<T, R>,
    two: T,
) {
    for c in 0..C {
        let factor = two * v.dot(m.column(c));
        for r in 0..R {
            m[(r, c)] = m[(r, c)] - factor * v[r];
        }
    }
}

impl<T: Float, const R: usize, const C: usize> Qr<T, R, C> {
    /// Vector x that minimizes the length of A x − b, or `None` if the columns of A are
    /// dependent up to rounding, or if the solution overflows. Does not compile if R < C.
    #[must_use]
    pub fn solve_least_squares(&self, b: Vector<T, R>) -> Option<Vector<T, C>> {
        const { assert!(R >= C, "fewer equations than unknowns") };
        // What a column adds to the previous ones, compared to its own length.
        let noise = T::from_f64(16.0) * T::EPSILON;
        if (0..C).any(|i| self.r[(i, i)].abs() <= noise * self.r.column(i).norm()) {
            return None;
        }
        let projected = self.q.transpose() * b;
        let mut x = Vector::new(array::from_fn(|i| projected[i]));
        for r in (0..C).rev() {
            x[r] = (r + 1..C).fold(x[r], |sum, c| sum - self.r[(r, c)] * x[c]) / self.r[(r, r)];
        }
        x.is_finite().then_some(x)
    }
}

/// Limit on the passes over all pairs of columns. Convergence is quadratic: less than ten
/// passes are enough in practice.
const MAX_SWEEPS: usize = 40;

/// Cosine and sine of the rotation that makes the symmetric matrix [[p, pq], [pq, q]]
/// diagonal. `pq` is not zero.
fn jacobi_rotation<T: Float>(p: T, q: T, pq: T) -> (T, T) {
    let one = T::one();
    let cotangent = (q - p) / (pq + pq); // Of twice the angle.
    let tangent = one / (cotangent.abs() + cotangent.hypot(one));
    let tangent = if cotangent < T::zero() {
        -tangent
    } else {
        tangent
    };
    let cosine = one / tangent.hypot(one);
    (cosine, cosine * tangent)
}

fn rotate_columns<T: Float, const R: usize, const C: usize>(
    m: &mut Matrix<T, R, C>,
    (p, q): (usize, usize),
    (cosine, sine): (T, T),
) {
    for r in 0..R {
        let (x, y) = (m[(r, p)], m[(r, q)]);
        m[(r, p)] = cosine * x - sine * y;
        m[(r, q)] = sine * x + cosine * y;
    }
}

fn pairs<const N: usize>() -> impl Iterator<Item = (usize, usize)> {
    (0..N).flat_map(|p| (p + 1..N).map(move |q| (p, q)))
}

/// Indices of the values, from the largest value to the smallest.
fn decreasing_order<T: Real, const N: usize>(values: Vector<T, N>) -> [usize; N] {
    let mut order = array::from_fn(|i| i);
    order.sort_unstable_by(|a: &usize, b: &usize| {
        values[*b]
            .partial_cmp(&values[*a])
            .unwrap_or(Ordering::Equal)
    });
    order
}

/// Eigenvalues and eigenvectors of a symmetric matrix. Obtained from
/// [`Matrix::symmetric_eigen`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SymmetricEigen<T, const N: usize> {
    /// Eigenvalues, from the largest to the smallest.
    pub values: Vector<T, N>,
    /// Orthogonal matrix: column i is an eigenvector of length 1 for value i.
    pub vectors: Matrix<T, N, N>,
}

impl<T: Float, const N: usize> Matrix<T, N, N> {
    /// Eigenvalues and eigenvectors of a symmetric matrix (Jacobi), or `None` if an element
    /// is infinite or NaN.
    ///
    /// The matrix is assumed to be symmetric: elements below the diagonal are ignored.
    #[must_use]
    pub fn symmetric_eigen(&self) -> Option<SymmetricEigen<T, N>> {
        let mut m = Self::from_fn(|r, c| self[(r.min(c), r.max(c))]);
        if !m.is_finite() {
            return None;
        }
        let scale = scale_of(&m);
        m = m.map(|x| x / scale);
        let mut vectors = Self::identity();
        for _ in 0..MAX_SWEEPS {
            let mut converged = true;
            for (p, q) in pairs::<N>() {
                // Elements of m are at most 1 at the start: this bound is relative.
                if m[(p, q)].abs() <= T::EPSILON * T::EPSILON {
                    continue;
                }
                converged = false;
                let rotation = jacobi_rotation(m[(p, p)], m[(q, q)], m[(p, q)]);
                rotate_columns(&mut vectors, (p, q), rotation);
                rotate_columns(&mut m, (p, q), rotation);
                m = m.transpose();
                rotate_columns(&mut m, (p, q), rotation);
                m[(p, q)] = T::zero(); // Zero up to rounding.
                m[(q, p)] = T::zero();
            }
            if converged {
                break;
            }
        }
        let values = m.diagonal();
        let order = decreasing_order(values);
        Some(SymmetricEigen {
            values: Vector::new(order.map(|i| values[i] * scale)),
            vectors: Matrix::from_columns(order.map(|i| vectors.column(i).to_array())),
        })
    }

    /// Singular value decomposition (one-sided Jacobi), or `None` if an element is infinite
    /// or NaN.
    #[must_use]
    pub fn svd(&self) -> Option<Svd<T, N>> {
        if !self.is_finite() {
            return None;
        }
        let scale = scale_of(self);
        // Invariant: A v = scale × m. At the end, the columns of m are orthogonal.
        let mut m = self.map(|x| x / scale);
        let mut v = Self::identity();
        let eight = T::from_f64(8.0);
        for _ in 0..MAX_SWEEPS {
            let mut converged = true;
            for (p, q) in pairs::<N>() {
                let (a, b) = (m.column(p), m.column(q));
                let dot = a.dot(b);
                if dot.abs() <= eight * T::EPSILON * a.norm() * b.norm() {
                    continue;
                }
                converged = false;
                let rotation = jacobi_rotation(a.norm_squared(), b.norm_squared(), dot);
                rotate_columns(&mut m, (p, q), rotation);
                rotate_columns(&mut v, (p, q), rotation);
            }
            if converged {
                break;
            }
        }
        let lengths = Vector::new(array::from_fn(|i| m.column(i).norm()));
        let order = decreasing_order(lengths);
        let mut u = Self::zero();
        for (i, &column) in order.iter().enumerate() {
            let negligible = eight * T::EPSILON * lengths[order[0]];
            let direction = if lengths[column] > negligible {
                m.column(column) / lengths[column]
            } else {
                // The direction of a null column is only rounding noise.
                orthogonal_direction(&u, i)
            };
            for r in 0..N {
                u[(r, i)] = direction[r];
            }
        }
        Some(Svd {
            u,
            values: Vector::new(order.map(|i| lengths[i] * scale)),
            v: Matrix::from_columns(order.map(|i| v.column(i).to_array())),
        })
    }
}

/// Divisor that brings the largest element to 1, so that no square overflows or underflows.
fn scale_of<T: Real, const R: usize, const C: usize>(m: &Matrix<T, R, C>) -> T {
    let scale = m.max_norm();
    if scale > T::zero() { scale } else { T::one() }
}

/// Unit vector orthogonal to the first `count` columns of `u`, which are orthonormal.
fn orthogonal_direction<T: Float, const N: usize>(
    u: &Matrix<T, N, N>,
    count: usize,
) -> Vector<T, N> {
    let reject = |v| (0..count).fold(v, |v: Vector<T, N>, i| v - u.column(i) * v.dot(u.column(i)));
    let identity = Matrix::<T, N, N>::identity();
    // The axis farthest from the span of the columns.
    let farthest =
        (0..N)
            .map(|i| reject(identity.column(i)))
            .fold(Vector::zero(), |best: Vector<T, N>, v| {
                if v.norm_squared() > best.norm_squared() {
                    v
                } else {
                    best
                }
            });
    // A second pass removes the rounding errors of the first one.
    let direction = reject(farthest);
    direction / direction.norm()
}

/// Factors A = U Σ Vᵀ: U and V are orthogonal, Σ is diagonal. Obtained from [`Matrix::svd`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Svd<T, const N: usize> {
    /// Orthogonal matrix of the left singular vectors, in columns.
    pub u: Matrix<T, N, N>,
    /// Singular values, positive or zero, from the largest to the smallest.
    pub values: Vector<T, N>,
    /// Orthogonal matrix of the right singular vectors, in columns. Not transposed.
    pub v: Matrix<T, N, N>,
}

impl<T: Float, const N: usize> Svd<T, N> {
    /// Ratio of the largest singular value to the smallest: how much the matrix can amplify
    /// relative errors. Infinite for a singular matrix, 1 for a rotation.
    #[must_use]
    pub fn condition_number(&self) -> T {
        if N == 0 || self.values[0] == T::zero() {
            return if N == 0 {
                T::one()
            } else {
                T::one() / T::zero()
            };
        }
        self.values[0] / self.values[N - 1]
    }
}
