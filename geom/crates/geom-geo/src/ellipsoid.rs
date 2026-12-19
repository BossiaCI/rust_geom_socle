// SPDX-License-Identifier: MIT OR Apache-2.0
//! Ellipsoids: the shape of the Earth in each coordinate system.

use crate::Error;

/// Ellipsoid of revolution, flattened at the poles.
///
/// The constants have the values of the EPSG registry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ellipsoid {
    semi_major: f64,
    flattening: f64,
}

impl Ellipsoid {
    /// GPS, and most recent data. EPSG 7030.
    pub const WGS84: Self = Self::from_inverse(6_378_137.0, 298.257_223_563);
    /// Reference frames ITRF, ETRS89, AFREF, RGF93. EPSG 7019.
    pub const GRS80: Self = Self::from_inverse(6_378_137.0, 298.257_222_101);
    /// West Africa, Tunisia, Algeria, Morocco. EPSG 7011.
    pub const CLARKE_1880_IGN: Self = Self::from_axes(6_378_249.2, 6_356_515.0);
    /// Sudan, Ethiopia, Nigeria. EPSG 7012.
    pub const CLARKE_1880_RGS: Self = Self::from_inverse(6_378_249.145, 293.465);
    /// Southern and eastern Africa (Arc 1950, Arc 1960, Cape). EPSG 7013.
    pub const CLARKE_1880_ARC: Self = Self::from_inverse(6_378_249.145, 293.466_307_7);
    /// North America (NAD27). EPSG 7008.
    pub const CLARKE_1866: Self = Self::from_axes(6_378_206.4, 6_356_583.8);
    /// Also called Hayford. Europe, Cameroon, Madagascar. EPSG 7022.
    pub const INTERNATIONAL_1924: Self = Self::from_inverse(6_378_388.0, 297.0);
    /// Central Europe. EPSG 7004.
    pub const BESSEL_1841: Self = Self::from_inverse(6_377_397.155, 299.152_812_8);
    /// Egypt. EPSG 7020.
    pub const HELMERT_1906: Self = Self::from_inverse(6_378_200.0, 298.3);
    /// Ghana. EPSG 7029.
    pub const WAR_OFFICE: Self = Self::from_inverse(6_378_300.0, 296.0);
    /// Eastern Europe, Guinea-Bissau, Somalia. EPSG 7024.
    pub const KRASSOWSKY_1940: Self = Self::from_inverse(6_378_245.0, 298.3);

    pub(crate) const fn from_inverse(semi_major: f64, inverse_flattening: f64) -> Self {
        Self {
            semi_major,
            flattening: 1.0 / inverse_flattening,
        }
    }

    pub(crate) const fn from_axes(semi_major: f64, semi_minor: f64) -> Self {
        Self {
            semi_major,
            flattening: (semi_major - semi_minor) / semi_major,
        }
    }

    /// Ellipsoid with this equatorial radius, in meters, and this flattening: 0 for a sphere.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidEllipsoid`] if the radius is not between 1 m and 10⁹ m, or the
    /// flattening not between 0 and 1/100. The Earth is at 1/298, and Mars at 1/170.
    pub fn new(semi_major: f64, flattening: f64) -> Result<Self, Error> {
        if (1.0..=1e9).contains(&semi_major) && (0.0..=0.01).contains(&flattening) {
            Ok(Self {
                semi_major,
                flattening,
            })
        } else {
            Err(Error::InvalidEllipsoid)
        }
    }

    /// Equatorial radius, `a`.
    #[must_use]
    pub const fn semi_major(&self) -> f64 {
        self.semi_major
    }

    /// Distance from the center to the poles, `b`.
    #[must_use]
    pub const fn semi_minor(&self) -> f64 {
        self.semi_major * (1.0 - self.flattening)
    }

    /// `f = (a − b) / a`.
    #[must_use]
    pub const fn flattening(&self) -> f64 {
        self.flattening
    }

    /// Square of the eccentricity, `e² = (a² − b²) / a²`.
    #[must_use]
    pub const fn eccentricity_squared(&self) -> f64 {
        self.flattening * (2.0 - self.flattening)
    }

    /// `(2a + b) / 3`: for formulas on a sphere, such as [`haversine`](crate::haversine).
    #[must_use]
    pub const fn mean_radius(&self) -> f64 {
        self.semi_major * (1.0 - self.flattening / 3.0)
    }
}
