#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Checks the dependency graph of the `geom` kernel (PLAN.md §3.2, PLAN-GLOBAL.md rule R1).

- Each internal crate only depends on the lower layers it is allowed to use.
- The kernel only uses allowed external dependencies (normal and build dependencies;
  dev-dependencies, used for differential testing, are unrestricted).

Usage: python3 scripts/check-layers.py [path/to/geom/Cargo.toml]
Exit code 1 on violation. Standard library only (Python >= 3.8).
"""
import json
import subprocess
import sys

# Allowed edges: crate -> permitted internal dependencies.
ALLOWED_INTERNAL = {
    "geom-num": set(),
    "geom-linalg": {"geom-num"},
    "geom-core": {"geom-num", "geom-linalg"},
    "geom-topo": {"geom-core"},
    "geom-index": {"geom-core"},
    "geom-algo": {"geom-core", "geom-topo", "geom-index"},
    "geom-curves": {"geom-core"},
    "geom-geo": {"geom-core"},
    "geom-io": {"geom-core", "geom-topo", "geom-index", "geom-algo", "geom-curves", "geom-geo"},
    "geom": {
        "geom-num", "geom-linalg", "geom-core", "geom-topo", "geom-index", "geom-algo",
        "geom-curves", "geom-geo", "geom-io",
    },
    # Development tools (not published).
    "geom-viz": {"geom-core"},
    "geom-testkit": {"geom-core", "geom-geo", "geom-io"},
}

# External dependencies allowed in published crates. Any addition requires an ADR.
ALLOWED_EXTERNAL_CORE = {"num-traits", "libm"}
# Interoperability (ADR-011): optional dependencies only.
ALLOWED_OPTIONAL = {"geom-linalg": {"mint"}}
# geom-io may use format and interoperability libraries, behind features.
ALLOWED_EXTERNAL_IO = ALLOWED_EXTERNAL_CORE | {
    "serde", "serde_json", "geo-types", "nalgebra", "glam", "mint",
}
DEV_CRATES = {"geom-viz", "geom-testkit"}


def main() -> int:
    manifest = sys.argv[1] if len(sys.argv) > 1 else "geom/Cargo.toml"
    proc = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps", "--manifest-path", manifest],
        capture_output=True, text=True,
    )
    if proc.returncode != 0:
        print("`cargo metadata` failed (dependency cycle or invalid manifest):")
        print(proc.stderr.strip())
        return 1
    meta = json.loads(proc.stdout)
    members = {p["name"]: p for p in meta["packages"]}
    errors = []

    for name, pkg in sorted(members.items()):
        if name not in ALLOWED_INTERNAL:
            errors.append(f"{name}: unknown crate, add it to ALLOWED_INTERNAL (and to the plan)")
            continue
        for dep in pkg["dependencies"]:
            if dep["kind"] == "dev":
                continue
            dname = dep["name"]
            if dname in ALLOWED_INTERNAL:
                if dname not in ALLOWED_INTERNAL[name]:
                    errors.append(f"{name} -> {dname}: forbidden edge between layers")
            elif name not in DEV_CRATES:
                allowed = ALLOWED_EXTERNAL_IO if name in ("geom-io", "geom") else ALLOWED_EXTERNAL_CORE
                if dep["optional"]:
                    allowed = allowed | ALLOWED_OPTIONAL.get(name, set())
                if dname not in allowed:
                    errors.append(f"{name} -> {dname}: external dependency not allowed (ADR required)")

    if errors:
        print("Layer graph violations:")
        for e in errors:
            print(f"  - {e}")
        return 1
    print(f"Layer graph OK ({len(members)} crates checked).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
