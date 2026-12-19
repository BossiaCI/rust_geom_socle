# rust_geom_socle

[English](README.md) · [Français](README.fr.md) · **Português**

Um núcleo geométrico escrito em Rust (`geom`) e as aplicações construídas sobre ele: uma **aplicação de mapas** vetoriais, um **SIG para África** e um **modelador 3D a nD**. Este repositório contém a **edição comunitária**.

> Estado: a parte 2D e geográfica do núcleo funciona e pode ser usada a partir deste repositório ([exemplo](geom/crates/geom/README.md), [arquitetura](geom/ARCHITECTURE.md), em inglês); ainda não está no crates.io. As aplicações ainda não começaram, exceto o teste gráfico [`apps/demos/hello-wgpu`](apps/demos/hello-wgpu/README.md) (desktop, Android, Web).

## Organização

| Pasta | Conteúdo | Licença |
|---|---|---|
| `geom/` | Workspace 1: núcleo `geom`, `no_std`, destinado ao crates.io | MIT OR Apache-2.0 |
| `apps/` | Workspace 2: plataforma comum (`plat-*`), ferramentas de dados, aplicações | AGPL-3.0-only (licença comercial disponível) |
| `data/` | Manifestos e [licenças](data/manifests/LICENSES.md) dos dados de teste (os dados não estão no git) | conforme o conjunto |
| `docs/` | Roteiro, planos, decisões de arquitetura (`adr/`), glossário | — |
| `scripts/` | Ferramentas do repositório (verificação de camadas, download de dados...) | — |

Os dois workspaces estão separados para que as dependências pesadas das aplicações (wgpu, egui...) nunca cheguem ao núcleo. O modelo completo de licenças está descrito em [LICENSE.md](LICENSE.md).

## Comandos habituais

```sh
# Núcleo
cd geom
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo nextest run --workspace
cargo build --target thumbv7em-none-eabihf --no-default-features --workspace --exclude geom-viz --exclude geom-testkit
cargo deny --config ../deny.toml check
python3 ../scripts/check-layers.py Cargo.toml

# Plataforma e aplicações
cd apps
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace

# Dados de teste (a partir da raiz): lista e depois download dos conjuntos de referência (141 MB)
scripts/fetch-data
scripts/fetch-data --group reference
```

A toolchain está fixada em `rust-toolchain.toml` e o rustup instala-a automaticamente. As ferramentas da CI instalam-se com `cargo install --locked cargo-nextest cargo-deny cargo-llvm-cov`.

## Contribuir

Ver [CONTRIBUTING.md](CONTRIBUTING.md) (em inglês). As contribuições externas serão aceites assim que o acordo de contribuição (CLA) estiver em vigor.
