// SPDX-License-Identifier: MIT OR Apache-2.0
//! Conversions from and to `mint` (ADR-011).

use crate::{Matrix, Point, Vector};

macro_rules! impl_conversions {
    ($($ours:ty, $theirs:ident, $to_array:ident, $from_array:ident;)*) => {$(
        impl<T: Copy> From<$ours> for mint::$theirs<T> {
            fn from(x: $ours) -> Self {
                Self::from(*x.$to_array())
            }
        }

        impl<T> From<mint::$theirs<T>> for $ours {
            fn from(x: mint::$theirs<T>) -> Self {
                Self::$from_array(x.into())
            }
        }
    )*};
}
impl_conversions! {
    Point<T, 2>, Point2, as_array, new;
    Point<T, 3>, Point3, as_array, new;
    Vector<T, 2>, Vector2, as_array, new;
    Vector<T, 3>, Vector3, as_array, new;
    Vector<T, 4>, Vector4, as_array, new;
    Matrix<T, 2, 2>, ColumnMatrix2, as_columns, from_columns;
    Matrix<T, 3, 3>, ColumnMatrix3, as_columns, from_columns;
    Matrix<T, 4, 4>, ColumnMatrix4, as_columns, from_columns;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let p = mint::Point3::from(Point::new([1, 2, 3]));
        assert_eq!((p.x, p.y, p.z), (1, 2, 3));
        assert_eq!(Point::from(p), Point::new([1, 2, 3]));
        let v = mint::Vector4::from(Vector::new([1, 2, 3, 4]));
        assert_eq!((v.x, v.w), (1, 4));
        assert_eq!(Vector::from(v), Vector::new([1, 2, 3, 4]));
        let m = Matrix::from_rows([[1, 2], [3, 4]]);
        let columns = mint::ColumnMatrix2::from(m);
        assert_eq!((columns.x.x, columns.x.y, columns.y.x), (1, 3, 2));
        assert_eq!(Matrix::from(columns), m);
    }
}
