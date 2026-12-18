// SPDX-License-Identifier: MIT OR Apache-2.0
//! Conversions from and to the types of `glam`, in `f32` and `f64`.
//!
//! ```
//! use geom_core::{Point, Vector};
//! use geom_io::glam::{FromGlam, ToGlam};
//!
//! let theirs = Point::new([1.0_f32, 2.0]).to_glam();
//! assert_eq!(theirs, glam::Vec2::new(1.0, 2.0));
//! // `glam` does not distinguish points from vectors.
//! assert_eq!(Vector::from_glam(theirs), Vector::new([1.0, 2.0]));
//! ```

use geom_core::{Matrix, Point, Vector};
use glam::{DMat2, DMat3, DMat4, DVec2, DVec3, DVec4, Mat2, Mat3, Mat4, Vec2, Vec3, Vec4};

/// Conversion to a type of `glam`.
pub trait ToGlam {
    /// Equivalent type.
    type Output;

    /// The same value, as a type of `glam`.
    #[must_use]
    fn to_glam(self) -> Self::Output;
}

/// Conversion from a type of `glam`.
pub trait FromGlam<S> {
    /// The same value.
    #[must_use]
    fn from_glam(source: S) -> Self;
}

macro_rules! impl_conversions {
    ($($ours:ty, $theirs:ident, $to_array:ident, $from_array:ident,
        $their_to_array:ident, $their_from_array:ident;)*) => {$(
        impl ToGlam for $ours {
            type Output = $theirs;

            fn to_glam(self) -> $theirs {
                $theirs::$their_from_array(self.$to_array())
            }
        }

        impl FromGlam<$theirs> for $ours {
            fn from_glam(source: $theirs) -> Self {
                Self::$from_array(source.$their_to_array())
            }
        }
    )*};
}
macro_rules! impl_coordinates {
    ($($type:ident<$scalar:ident, $n:literal> $theirs:ident;)*) => {
        impl_conversions!($(
            $type<$scalar, $n>, $theirs, to_array, new, to_array, from_array;
        )*);
    };
}
impl_coordinates! {
    Point<f32, 2> Vec2;
    Point<f32, 3> Vec3;
    Point<f64, 2> DVec2;
    Point<f64, 3> DVec3;
    Vector<f32, 2> Vec2;
    Vector<f32, 3> Vec3;
    Vector<f32, 4> Vec4;
    Vector<f64, 2> DVec2;
    Vector<f64, 3> DVec3;
    Vector<f64, 4> DVec4;
}
macro_rules! impl_matrices {
    ($($scalar:ident $n:literal $theirs:ident;)*) => {
        impl_conversions!($(
            Matrix<$scalar, $n, $n>, $theirs, as_columns, from_columns,
                to_cols_array_2d, from_cols_array_2d;
        )*);
    };
}
impl_matrices! {
    f32 2 Mat2;
    f32 3 Mat3;
    f32 4 Mat4;
    f64 2 DMat2;
    f64 3 DMat3;
    f64 4 DMat4;
}
