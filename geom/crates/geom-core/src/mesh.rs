// SPDX-License-Identifier: MIT OR Apache-2.0
//! Triangle mesh.

use alloc::vec::Vec;

use geom_linalg::Point;
use geom_num::Scalar;

use crate::measure::zero;
use crate::{Aabb, Area, AreaCoord, BoundingBox, Error, Triangle};

/// Triangles that share their vertices.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IndexedMesh<T, const N: usize = 2> {
    vertices: Vec<Point<T, N>>,
    triangles: Vec<[u32; 3]>,
}

impl<T, const N: usize> IndexedMesh<T, N> {
    /// Mesh whose triangles refer to vertices by position in `vertices`.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidIndex`] if a triangle refers to a vertex that does not exist.
    pub fn new(vertices: Vec<Point<T, N>>, triangles: Vec<[u32; 3]>) -> Result<Self, Error> {
        let exists = |i: u32| usize::try_from(i).is_ok_and(|i| i < vertices.len());
        match triangles.as_flattened().iter().find(|i| !exists(**i)) {
            Some(&index) => Err(Error::InvalidIndex { index }),
            None => Ok(Self {
                vertices,
                triangles,
            }),
        }
    }

    /// The vertices.
    #[must_use]
    pub fn vertices(&self) -> &[Point<T, N>] {
        &self.vertices
    }

    /// Positions of the corners of each triangle in [`IndexedMesh::vertices`].
    #[must_use]
    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }
}

impl<T: Scalar, const N: usize> IndexedMesh<T, N> {
    /// The triangles, with their coordinates.
    pub fn shapes(&self) -> impl Iterator<Item = Triangle<T, N>> + '_ {
        // The constructor checked the positions, and u32 fits in usize where they exist.
        let corner = |i: u32| self.vertices[i as usize];
        self.triangles.iter().map(move |t| Triangle {
            points: t.map(corner),
        })
    }
}

impl<T: AreaCoord> Area for IndexedMesh<T> {
    type Output = T::Area;

    fn area(&self) -> T::Area {
        self.shapes().fold(zero(), |sum, t| sum + t.area())
    }
}

impl<T: Scalar, const N: usize> BoundingBox<T, N> for IndexedMesh<T, N> {
    fn bounding_box(&self) -> Option<Aabb<T, N>> {
        Aabb::from_points(self.vertices.iter().copied())
    }
}
