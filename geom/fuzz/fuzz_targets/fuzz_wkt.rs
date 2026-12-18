// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading any text gives an error or a geometry that can be written and read again.
#![no_main]

use geom_io::wkt;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    if let Ok(geometry) = wkt::read::<f64>(text) {
        assert_eq!(wkt::read::<f64>(&wkt::write(&geometry)), Ok(geometry));
    }
});
