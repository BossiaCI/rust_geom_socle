// SPDX-License-Identifier: MIT OR Apache-2.0
//! Conversions from and to the types of `nalgebra`, in any dimension.
//!
//! ```
//! use geom_core::Point;
//! use geom_io::nalgebra::{FromNalgebra, ToNalgebra};
//!
//! let theirs = Point::new([1.0, 2.0]).to_nalgebra();
//! assert_eq!(theirs, nalgebra::Point2::new(1.0, 2.0));
//! assert_eq!(Point::from_nalgebra(theirs), Point::new([1.0, 2.0]));
//! ```

use geom_core::{Matrix, Point, Vector};
use nalgebra::{ArrayStorage, SMatrix, SVector, Scalar};

/// Conversion to a type of `nalgebra`.
pub trait ToNalgebra {
    /// Equivalent type.
    type Output;

    /// The same value, as a type of `nalgebra`.
    #[must_use]
    fn to_nalgebra(self) -> Self::Output;
}

/// Conversion from a type of `nalgebra`.
pub trait FromNalgebra<S> {
    /// The same value.
    #[must_use]
    fn from_nalgebra(source: S) -> Self;
}

impl<T: Scalar + Copy, const N: usize> ToNalgebra for Point<T, N> {
    type Output = nalgebra::Point<T, N>;

    fn to_nalgebra(self) -> Self::Output {
        self.to_vector().to_nalgebra().into()
    }
}

impl<T: Scalar, const N: usize> FromNalgebra<nalgebra::Point<T, N>> for Point<T, N> {
    fn from_nalgebra(source: nalgebra::Point<T, N>) -> Self {
        Self::new(source.into())
    }
}

impl<T: Scalar, const N: usize> ToNalgebra for Vector<T, N> {
    type Output = SVector<T, N>;

    fn to_nalgebra(self) -> Self::Output {
        SVector::from_data(ArrayStorage([self.into()]))
    }
}

impl<T: Scalar, const N: usize> FromNalgebra<SVector<T, N>> for Vector<T, N> {
    fn from_nalgebra(source: SVector<T, N>) -> Self {
        Self::new(source.into())
    }
}

impl<T: Scalar + Copy, const R: usize, const C: usize> ToNalgebra for Matrix<T, R, C> {
    type Output = SMatrix<T, R, C>;

    fn to_nalgebra(self) -> Self::Output {
        SMatrix::from_data(ArrayStorage(*self.as_columns()))
    }
}

impl<T: Scalar, const R: usize, const C: usize> FromNalgebra<SMatrix<T, R, C>> for Matrix<T, R, C> {
    fn from_nalgebra(source: SMatrix<T, R, C>) -> Self {
        Self::from_columns(source.data.0)
    }
}
