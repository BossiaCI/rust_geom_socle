# Contributing

Thank you for your interest! A few rules keep this project coherent.

## Before opening a pull request

- **CLA required.** Contributions are accepted under a Contributor License Agreement (ADR-0010). It lets the project also distribute the AGPL parts under a commercial license. **Until the CLA is published, external pull requests cannot be merged**, but issues and discussions are welcome.
- Discuss significant changes in an issue first. Architectural changes need an ADR (`docs/adr/0000-modele.md`).

## Languages (ADR-0021)

- Code, identifiers, rustdoc, comments, commit messages, pull requests and CHANGELOG: **English**.
- README, user guides and application UIs: English, French and Portuguese. Use the terms in [`docs/glossary.md`](docs/glossary.md).

## Quality bar

- `cargo fmt`, `cargo clippy -D warnings`, tests and `cargo deny` must pass (see the README for the commands).
- Kernel (`geom/`): `no_std` compatible, no `panic!` reachable from the public API, never `==` on floats, every public item documented with an example.
- Respect the layer graph (`scripts/check-layers.py`). Third-party dependencies must use permissive licenses (`deny.toml`).
- Every new source file starts with its SPDX header:
  - `geom/`: `// SPDX-License-Identifier: MIT OR Apache-2.0`
  - `apps/`: `// SPDX-License-Identifier: AGPL-3.0-only`
