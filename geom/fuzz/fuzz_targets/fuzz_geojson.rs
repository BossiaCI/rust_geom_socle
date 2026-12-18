// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading any text gives an error or features that can be written and read again.
#![no_main]

use geom_io::geojson;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    if let Ok(features) = geojson::read(text) {
        // Compares texts, since Z may be NaN.
        let written = geojson::write(&features).expect("finite, without M");
        let again = geojson::read(&written).expect("just written");
        assert_eq!(geojson::write(&again).expect("finite, without M"), written);
    }
});
