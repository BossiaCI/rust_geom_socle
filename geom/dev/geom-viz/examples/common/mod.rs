// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared by the examples.

use core::error::Error;
use std::fs;
use std::path::Path;

use geom_viz::Svg;

/// Writes `target/svg/<name>.svg`.
pub(crate) fn save(name: &str, svg: &Svg) -> Result<(), Box<dyn Error>> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/svg");
    fs::create_dir_all(&folder)?;
    let path = folder.canonicalize()?.join(name).with_extension("svg");
    fs::write(&path, svg.to_string())?;
    println!("{}", path.display());
    Ok(())
}
