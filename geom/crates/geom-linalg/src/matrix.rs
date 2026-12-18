// SPDX-License-Identifier: MIT OR Apache-2.0
//! Matrices.

use core::array;
use core::ops::{Add, Index, IndexMut, Mul, Neg, Sub};

use geom_num::{Real, Scalar};

use crate::{Lu, Vector};

/// Matrix of R rows and C columns, stored by columns.
///
/// Elements are indexed by `(row, column)`, starting at 0.
///
/// ```
/// use geom_linalg::{Matrix, Vector};
///
/// let m = Matrix::from_rows([[1.0, 2.0], [3.0, 4.0]]);
/// assert_eq!(m[(0, 1)], 2.0);
/// assert_eq!(m * Vector::new([1.0, 0.0]), Vector::new([1.0, 3.0]));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Matrix<T, const R: usize, const C: usize> {
    columns: [[T; R]; C],
}

/// 2 × 2 matrix.
pub type Matrix2<T> = Matrix<T, 2, 2>;
/// 3 × 3 matrix.
pub type Matrix3<T> = Matrix<T, 3, 3>;
/// 4 × 4 matrix.
pub type Matrix4<T> = Matrix<T, 4, 4>;

impl<T, const R: usize, const C: usize> Matrix<T, R, C> {
    /// Matrix with these columns.
    pub const fn from_columns(columns: [[T; R]; C]) -> Self {
        Self { columns }
    }

    /// The columns, contiguous in memory: the layout expected by GPU interfaces.
    pub const fn as_columns(&self) -> &[[T; R]; C] {
        &self.columns
    }
}

/// Panics if the row or the column is out of bounds, like arrays.
impl<T, const R: usize, const C: usize> Index<(usize, usize)> for Matrix<T, R, C> {
    type Output = T;

    #[inline]
    fn index(&self, (row, column): (usize, usize)) -> &T {
        &self.columns[column][row]
    }
}

impl<T, const R: usize, const C: usize> IndexMut<(usize, usize)> for Matrix<T, R, C> {
    #[inline]
    fn index_mut(&mut self, (row, column): (usize, usize)) -> &mut T {
        &mut self.columns[column][row]
    }
}

impl<T: Copy, const R: usize, const C: usize> Matrix<T, R, C> {
    /// Matrix whose element at (row, column) is `f(row, column)`.
    #[inline]
    #[must_use]
    pub fn from_fn(mut f: impl FnMut(usize, usize) -> T) -> Self {
        Self::from_columns(array::from_fn(|c| array::from_fn(|r| f(r, c))))
    }

    /// Matrix with these rows: the usual way to write one in code.
    #[must_use]
    pub fn from_rows(rows: [[T; C]; R]) -> Self {
        Self::from_fn(|r, c| rows[r][c])
    }

    /// A column.
    ///
    /// # Panics
    ///
    /// If `i` is not less than C.
    #[inline]
    #[must_use]
    pub fn column(&self, i: usize) -> Vector<T, R> {
        Vector::new(self.columns[i])
    }

    /// A row.
    ///
    /// # Panics
    ///
    /// If `i` is not less than R.
    #[inline]
    #[must_use]
    pub fn row(&self, i: usize) -> Vector<T, C> {
        Vector::new(array::from_fn(|c| self[(i, c)]))
    }

    /// Exchanges rows and columns.
    #[must_use]
    pub fn transpose(&self) -> Matrix<T, C, R> {
        Matrix::from_fn(|r, c| self[(c, r)])
    }

    /// Applies a function to each element.
    #[must_use]
    pub fn map<U: Copy>(&self, mut f: impl FnMut(T) -> U) -> Matrix<U, R, C> {
        Matrix::from_fn(|r, c| f(self[(r, c)]))
    }
}

impl<T: Scalar, const R: usize, const C: usize> Matrix<T, R, C> {
    /// Matrix whose elements are all zero.
    #[must_use]
    pub fn zero() -> Self {
        Self::from_fn(|_, _| T::zero())
    }
}

impl<T: Real, const R: usize, const C: usize> Matrix<T, R, C> {
    /// Largest magnitude of an element.
    #[must_use]
    pub fn max_norm(&self) -> T {
        self.columns
            .iter()
            .fold(T::zero(), |m, c| m.max(Vector::new(*c).max_norm()))
    }

    /// Whether no element is infinite or NaN.
    #[must_use]
    pub fn is_finite(&self) -> bool {
        self.columns.iter().all(|c| Vector::new(*c).is_finite())
    }
}

impl<T: Scalar, const N: usize> Matrix<T, N, N> {
    /// Matrix that changes nothing: ones on the diagonal, zeros elsewhere.
    #[must_use]
    pub fn identity() -> Self {
        Self::from_diagonal(Vector::new([T::one(); N]))
    }

    /// Matrix with these values on the diagonal, zeros elsewhere.
    #[must_use]
    pub fn from_diagonal(diagonal: Vector<T, N>) -> Self {
        Self::from_fn(|r, c| if r == c { diagonal[r] } else { T::zero() })
    }

    /// Values on the diagonal.
    #[must_use]
    pub fn diagonal(&self) -> Vector<T, N> {
        Vector::new(array::from_fn(|i| self[(i, i)]))
    }
}

impl<T: Real, const N: usize> Matrix<T, N, N> {
    /// Determinant: closed formula up to dimension 3, LU decomposition above.
    ///
    /// Rounded: near zero, its sign is not reliable. For the orientation of points, use the
    /// predicates of `geom-num`. To know whether a matrix is invertible, use
    /// [`Matrix::inverse`].
    #[must_use]
    pub fn determinant(&self) -> T {
        let m = |r, c| self[(r, c)];
        let minor = |r: usize, s: usize| m(r, 0) * m(s, 1) - m(r, 1) * m(s, 0);
        match N {
            0 => T::one(),
            1 => m(0, 0),
            2 if self.has_safe_products() => minor(0, 1),
            3 if self.has_safe_products() => {
                m(0, 2) * minor(1, 2) - m(1, 2) * minor(0, 2) + m(2, 2) * minor(0, 1)
            }
            _ => self.lu().determinant(),
        }
    }

    /// Whether no product of three elements can overflow, or underflow and lose digits.
    fn has_safe_products(&self) -> bool {
        let elements = self.columns.as_flattened().iter().map(|x| x.abs());
        let (min, max) = elements.fold((T::one(), T::one()), |(min, max), x| {
            (if x > T::zero() { min.min(x) } else { min }, max.max(x))
        });
        let largest = max * max * max;
        // Room for the sum of six products.
        let is_small = (largest / T::EPSILON).is_finite();
        is_small && min * min * min * T::EPSILON >= T::MIN_POSITIVE
    }

    /// LU decomposition with partial pivoting.
    #[must_use]
    pub fn lu(&self) -> Lu<T, N> {
        Lu::new(*self)
    }

    /// Inverse, or `None` if the matrix is singular, or so close to singular that rounding
    /// errors may leave no correct digit in the result.
    ///
    /// Only to keep and reuse the inverse. To solve one linear system, [`Lu::solve`] is
    /// faster and more accurate.
    #[must_use]
    pub fn inverse(&self) -> Option<Self> {
        let inverse = self.lu().inverse()?;
        // Skeel's condition number: the norm of |A⁻¹| |A|. Unlike the usual one, it does not
        // reject a matrix only because its rows have different scales.
        let condition = (0..N).fold(T::zero(), |max, r| {
            let row = (0..N).fold(T::zero(), |sum, c| {
                let column = self.column(c).map(Real::abs);
                sum + inverse.row(r).map(Real::abs).dot(column)
            });
            max.max(row)
        });
        (condition * T::EPSILON < T::one()).then_some(inverse)
    }
}

impl<T: Scalar, const R: usize, const K: usize, const C: usize> Mul<Matrix<T, K, C>>
    for Matrix<T, R, K>
{
    type Output = Matrix<T, R, C>;

    #[inline]
    fn mul(self, other: Matrix<T, K, C>) -> Matrix<T, R, C> {
        Matrix::from_columns(other.columns.map(|c| (self * Vector::new(c)).to_array()))
    }
}

impl<T: Scalar, const R: usize, const C: usize> Mul<Vector<T, C>> for Matrix<T, R, C> {
    type Output = Vector<T, R>;

    #[inline]
    fn mul(self, v: Vector<T, C>) -> Vector<T, R> {
        (0..C).map(|c| self.column(c) * v[c]).sum()
    }
}

impl<T: Scalar, const R: usize, const C: usize> Mul<T> for Matrix<T, R, C> {
    type Output = Self;

    fn mul(self, factor: T) -> Self {
        self.map(|x| x * factor)
    }
}

impl<T: Scalar, const R: usize, const C: usize> Add for Matrix<T, R, C> {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::from_fn(|r, c| self[(r, c)] + other[(r, c)])
    }
}

impl<T: Scalar, const R: usize, const C: usize> Sub for Matrix<T, R, C> {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::from_fn(|r, c| self[(r, c)] - other[(r, c)])
    }
}

impl<T: Scalar, const R: usize, const C: usize> Neg for Matrix<T, R, C> {
    type Output = Self;

    fn neg(self) -> Self {
        self.map(|x| -x)
    }
}
