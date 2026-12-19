// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reader of the JTS XML test suite.
//!
//! The files are not in the repository (ADR-010). To download them: `scripts/fetch-data jts`.

use std::io::ErrorKind;
use std::path::PathBuf;
use std::{env, fs};

use geom_core::Geometry;
use geom_io::{wkb, wkt};

/// Operation of a test case, with its expected result.
#[derive(Debug, Clone)]
pub struct Case {
    /// File and description, to find the case again.
    pub name: String,
    /// First geometry of the operation, in WKT or in hexadecimal WKB: see [`read`].
    pub a: String,
    /// Second geometry, if any.
    pub b: Option<String>,
    /// Third argument, if any.
    pub parameter: Option<String>,
    /// Number of steps per unit of the grid, if the file asks for one.
    pub scale: Option<f64>,
    /// Expected result.
    pub expected: String,
}

fn folder() -> PathBuf {
    let cache = env::var_os("GEOM_DATA_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/cache"),
        PathBuf::from,
    );
    cache.join("jts")
}

/// Sorted names of the files of a folder, as [`cases`] takes them, or `None` if they are not
/// downloaded. Like for `cases`, this is an error with `GEOM_REQUIRE_DATA`.
#[must_use]
pub fn files(name: &str) -> Option<Vec<String>> {
    let entries = match fs::read_dir(folder().join(name)) {
        Err(e) if e.kind() == ErrorKind::NotFound && env::var_os("GEOM_REQUIRE_DATA").is_none() => {
            return None;
        }
        entries => entries.expect("a folder of the suite"),
    };
    let file = |entry: std::io::Result<fs::DirEntry>| {
        let file = entry.expect("a file of the suite").file_name();
        format!("{name}/{}", file.to_string_lossy())
    };
    let mut files: Vec<_> = entries.map(file).collect();
    files.sort_unstable();
    Some(files)
}

/// Cases of an operation in some files, or `None` if the files are not downloaded.
///
/// With the `GEOM_REQUIRE_DATA` environment variable, missing files are an error: for CI.
#[must_use]
pub fn cases(files: &[&str], operation: &str) -> Option<Vec<Case>> {
    let folder = folder();
    let is_required = env::var_os("GEOM_REQUIRE_DATA").is_some();
    let mut cases = Vec::new();
    for file in files {
        let text = match fs::read_to_string(folder.join(file)) {
            // The download may have stopped before the end.
            Err(e) if e.kind() == ErrorKind::NotFound && !is_required => return None,
            result => result.expect("a file of the suite"),
        };
        let document = roxmltree::Document::parse(&text).expect("valid XML");
        let model = document
            .descendants()
            .find(|node| node.has_tag_name("precisionModel"));
        let scale = model.and_then(|node| node.attribute("scale")?.parse().ok());
        for case in document
            .descendants()
            .filter(|node| node.has_tag_name("case"))
        {
            let text = |tag: &str| {
                let node = case.children().find(|node| node.has_tag_name(tag));
                node.and_then(|node| node.text())
                    .unwrap_or_default()
                    .trim()
                    .to_owned()
            };
            let is_operation = |node: &roxmltree::Node<'_, '_>| {
                let name = node.attribute("name").unwrap_or_default();
                node.has_tag_name("op") && name.eq_ignore_ascii_case(operation)
            };
            // The operation names its arguments: `arg1="A"`.
            let geometry = |node: &roxmltree::Node<'_, '_>, argument| {
                let name = node.attribute(argument)?;
                Some(text(name.to_ascii_lowercase().as_str()))
            };
            cases.extend(case.descendants().filter(is_operation).map(|node| Case {
                name: format!("{file}: {}", text("desc")),
                a: geometry(&node, "arg1").unwrap_or_else(|| text("a")),
                b: geometry(&node, "arg2"),
                parameter: node.attribute("arg3").map(str::to_owned),
                scale,
                expected: node.text().unwrap_or_default().trim().to_owned(),
            }));
        }
    }
    Some(cases)
}

/// Geometry in WKT or in hexadecimal WKB, or `None` if our types cannot represent it.
#[must_use]
pub fn read(text: &str) -> Option<Geometry<f64>> {
    if !text.starts_with(|c: char| c.is_ascii_digit()) {
        return wkt::read(text).ok();
    }
    let digits: Vec<_> = text.chars().filter_map(|c| c.to_digit(16)).collect();
    let bytes = digits
        .chunks(2)
        .map(|pair| pair.iter().fold(0, |byte, digit| 16 * byte + digit));
    let bytes: Vec<u8> = bytes.filter_map(|byte| u8::try_from(byte).ok()).collect();
    wkb::read(&bytes)
        .ok()
        .map(|(geometry, _)| geometry.into_parts().0)
}
