// SPDX-License-Identifier: MIT OR Apache-2.0
//! Geometry kernel, generic over dimension and precision: facade and prelude.
//!
//! Layer: **Facade**. Milestone(s): -. See `docs/PLAN.md`.
//!
//! This crate is `no_std`; the `std` feature (default) enables the standard library,
//! the `libm` feature provides math functions without `std` (ADR-004).
#![no_std]

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;

pub use geom_algo as algo;
pub use geom_core as shapes;
pub use geom_curves as curves;
pub use geom_geo as geo;
pub use geom_index as index;
pub use geom_io as io;
pub use geom_linalg as linalg;
pub use geom_num as num;
pub use geom_topo as topo;

/// Version of the `geom` crate, as published.
///
/// ```
/// assert!(geom::VERSION.starts_with("0."));
/// ```
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Prelude: commonly used types and traits (filled in from milestone J3 on).
pub mod prelude {}

#[cfg(test)]
mod tests {
    use super::VERSION;

    /// Smoke test: the facade links every layer and exposes a SemVer version.
    #[test]
    fn version_is_semver() {
        let parts: alloc::vec::Vec<&str> = VERSION.split('.').collect();
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|p| p.parse::<u32>().is_ok()));
    }
}
