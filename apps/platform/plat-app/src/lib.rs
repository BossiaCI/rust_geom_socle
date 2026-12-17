// SPDX-License-Identifier: AGPL-3.0-only
//! Application shell shared by the three applications (PLAN-GLOBAL.md §4.1).
//!
//! Planned: event loop (`eframe`/`winit`), platform ports (files, network, GPS, storage),
//! logging (`tracing`). The "hello wgpu" with a depth buffer and a perspective camera
//! (rule R8) comes next.

/// Version of the `geom` kernel in use, for "About" screens and bug reports.
pub fn geom_version() -> &'static str {
    geom::VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_version() {
        assert_eq!(geom_version(), "0.0.1");
    }
}
