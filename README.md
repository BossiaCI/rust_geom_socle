# rust_geom_socle

**English** · [Français](README.fr.md) · [Português](README.pt.md)

A geometry kernel written in Rust (`geom`), and the applications built on it: a vector **map app**, a **GIS for Africa**, and a **3D-to-nD modeler**. This repository is the **community edition**.

> Status: the 2D and geographic part of the kernel works, and can be used from this repository ([example](geom/crates/geom/README.md), [architecture](geom/ARCHITECTURE.md)); it is not on crates.io yet. The applications have not started, except the graphics smoke test [`apps/demos/hello-wgpu`](apps/demos/hello-wgpu/README.md) (desktop, Android, Web).

## Layout

| Folder | Content | License |
|---|---|---|
| `geom/` | Workspace 1: the `geom` kernel, `no_std`, to be published on crates.io | MIT OR Apache-2.0 |
| `apps/` | Workspace 2: shared platform (`plat-*`), data tools, applications | AGPL-3.0-only (commercial license available) |
| `data/` | Manifests and [licenses](data/manifests/LICENSES.md) of the test data (the data itself is not in git) | per dataset |
| `docs/` | Roadmap, plans, architecture decisions (`adr/`), glossary | — |
| `scripts/` | Repository tooling (layer check, data download...) | — |

The two workspaces are kept apart so that the heavy dependencies of the apps (wgpu, egui...) never reach the kernel. See [LICENSE.md](LICENSE.md) for the full licensing model.

## Common commands

```sh
# Kernel
cd geom
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo nextest run --workspace
cargo build --target thumbv7em-none-eabihf --no-default-features --workspace --exclude geom-viz --exclude geom-testkit
cargo deny --config ../deny.toml check
python3 ../scripts/check-layers.py Cargo.toml

# Platform and applications
cd apps
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace

# Test data (from the root): list, then download the reference datasets (141 MB)
scripts/fetch-data
scripts/fetch-data --group reference
```

The toolchain is pinned in `rust-toolchain.toml` and installed automatically by rustup. The CI tools can be installed with `cargo install --locked cargo-nextest cargo-deny cargo-llvm-cov`.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). External contributions will be accepted once the contributor license agreement (CLA) is in place.
