// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reader of the JTS XML test suite.
//!
//! The files are not in the repository (ADR-010). To download them: `scripts/fetch-data jts`.

use std::path::PathBuf;
use std::{env, fs};

/// Operation of a test case, with its expected result.
#[derive(Debug, Clone)]
pub struct Case {
    /// File and description, to find the case again.
    pub name: String,
    /// First geometry, in WKT.
    pub a: String,
    /// Expected result.
    pub expected: String,
}

/// Cases of an operation in some files, or `None` if the files are not downloaded.
///
/// With the `GEOM_REQUIRE_DATA` environment variable, missing files are an error: for CI.
#[must_use]
pub fn cases(files: &[&str], operation: &str) -> Option<Vec<Case>> {
    let cache = env::var_os("GEOM_DATA_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/cache"),
        PathBuf::from,
    );
    let folder = cache.join("jts");
    let is_required = env::var_os("GEOM_REQUIRE_DATA").is_some();
    if !folder.is_dir() {
        assert!(!is_required, "no data in {}", folder.display());
        return None;
    }
    let mut cases = Vec::new();
    for file in files {
        let path = folder.join(file);
        if !path.exists() {
            // The download may have stopped before the end.
            assert!(!is_required, "no file {}", path.display());
            return None;
        }
        let text = fs::read_to_string(path).expect("a file of the suite");
        let document = roxmltree::Document::parse(&text).expect("valid XML");
        for case in document
            .descendants()
            .filter(|node| node.has_tag_name("case"))
        {
            let text = |tag| {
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
            cases.extend(case.descendants().filter(is_operation).map(|node| Case {
                name: format!("{file}: {}", text("desc")),
                a: text("a"),
                expected: node.text().unwrap_or_default().trim().to_owned(),
            }));
        }
    }
    Some(cases)
}
