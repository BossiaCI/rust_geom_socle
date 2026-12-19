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
    /// Second geometry, or number such as the distance of a buffer, if any.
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

/// Sorted names of the files of a folder, as [`cases`] takes them. They come from the manifest,
/// not from the disk: `scripts/fetch-data` has checked these files, and no other.
#[must_use]
pub fn files(folder: &str) -> Vec<String> {
    let manifest = include_str!("../../../../data/manifests/jts.toml");
    let paths = manifest.lines().filter_map(|line| {
        let path = line.strip_prefix("path = \"")?.strip_suffix('"')?;
        let name = path.strip_prefix(folder)?.strip_prefix('/')?;
        (!name.contains('/')).then(|| path.to_owned())
    });
    let mut files: Vec<_> = paths.collect();
    files.sort_unstable();
    files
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
                let text = text(name.to_ascii_lowercase().as_str());
                Some(if text.is_empty() {
                    name.to_owned()
                } else {
                    text
                })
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
