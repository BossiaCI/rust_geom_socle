// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading any bytes gives an error or a geometry that can be written and read again.
#![no_main]

use geom_io::wkb::{self, ByteOrder};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    if let Ok((geometry, srid)) = wkb::read(bytes) {
        for order in [ByteOrder::BigEndian, ByteOrder::LittleEndian] {
            // Compares bytes, since Z and M may be NaN.
            let iso = wkb::write(&geometry, order).expect("small");
            let (again, _) = wkb::read(&iso).expect("just written");
            assert_eq!(wkb::write(&again, order).expect("small"), iso);
            let ewkb = wkb::write_ewkb(&geometry, srid, order).expect("small");
            let (again, again_srid) = wkb::read(&ewkb).expect("just written");
            assert_eq!(again_srid, srid);
            assert_eq!(wkb::write(&again, order).expect("small"), iso);
        }
    }
});
