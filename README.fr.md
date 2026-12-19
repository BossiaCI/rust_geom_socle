# rust_geom_socle

[English](README.md) · **Français** · [Português](README.pt.md)

Un noyau géométrique écrit en Rust (`geom`), et les applications construites dessus : une **application de cartes** vectorielles, un **SIG pour l'Afrique** et un **modeleur 3D à nD**. Ce dépôt contient l'**édition communautaire**.

> État : la partie 2D et géographique du noyau fonctionne et s'utilise depuis ce dépôt ([exemple](geom/crates/geom/README.md), [architecture](geom/ARCHITECTURE.md), en anglais) ; elle n'est pas encore sur crates.io. Les applications ne sont pas commencées, sauf le test graphique [`apps/demos/hello-wgpu`](apps/demos/hello-wgpu/README.md) (desktop, Android, Web).

## Organisation

| Dossier | Contenu | Licence |
|---|---|---|
| `geom/` | Workspace 1 : noyau `geom`, `no_std`, destiné à crates.io | MIT OR Apache-2.0 |
| `apps/` | Workspace 2 : plateforme commune (`plat-*`), outils de données, applications | AGPL-3.0-only (licence commerciale disponible) |
| `data/` | Manifestes et [licences](data/manifests/LICENSES.md) des données de test (les données ne sont pas dans git) | selon le jeu |
| `docs/` | Feuille de route, plans, décisions d'architecture (`adr/`), glossaire | — |
| `scripts/` | Outils du dépôt (vérification des couches, téléchargement des données…) | — |

Les deux workspaces sont séparés pour que les dépendances lourdes des applications (wgpu, egui…) n'atteignent jamais le noyau. Le modèle de licences complet est décrit dans [LICENSE.md](LICENSE.md).

## Commandes courantes

```sh
# Noyau
cd geom
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo nextest run --workspace
cargo build --target thumbv7em-none-eabihf --no-default-features --workspace --exclude geom-viz --exclude geom-testkit
cargo deny --config ../deny.toml check
python3 ../scripts/check-layers.py Cargo.toml

# Plateforme et applications
cd apps
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace

# Données de test (depuis la racine) : liste, puis téléchargement des jeux de référence (141 Mo)
scripts/fetch-data
scripts/fetch-data --group reference
```

La toolchain est épinglée dans `rust-toolchain.toml`, et rustup l'installe automatiquement. Les outils de la CI s'installent avec `cargo install --locked cargo-nextest cargo-deny cargo-llvm-cov`.

## Contribuer

Voir [CONTRIBUTING.md](CONTRIBUTING.md) (en anglais). Les contributions externes seront acceptées dès que l'accord de contribution (CLA) sera en place.
