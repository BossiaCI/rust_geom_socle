# ADR-0001 : Toolchain, MSRV et édition

> **Summary (EN)** — Stable Rust only. The toolchain is pinned in `rust-toolchain.toml`; the minimum supported Rust version (MSRV) is the pinned stable minus two releases and is checked in CI. Edition 2024, resolver 3. Nightly features are never required: they may only appear behind an opt-in `nightly` feature.

- **Statut** : accepté (2026-12-17), déjà appliqué dans les deux workspaces
- **Concerne** : `geom/`, `apps/`, CI

## Contexte

Plusieurs besoins du noyau font envie sur nightly : `generic_const_exprs` pour `Matrix<T, N+1, N+1>`, la SIMD portable (`std::simd`) et les alias de traits. Une bibliothèque qui exige nightly n'est pas adoptée et casse à chaque mise à jour. À l'inverse, suivre chaque nouvelle version stable sans politique de MSRV oblige les utilisateurs à mettre à jour leur compilateur sans arrêt.

## Options envisagées

1. **Nightly épinglé** : accès à toutes les fonctionnalités, mais une bibliothèque inutilisable pour la plupart des projets.
2. **Stable, sans MSRV déclarée** : simple, mais imprévisible pour les utilisateurs.
3. **Stable épinglé, MSRV = stable − 2** : builds reproductibles, et une fenêtre d'environ 12 semaines pour les utilisateurs.

## Décision

Option 3.

- `rust-toolchain.toml` épingle une version stable précise (aujourd'hui **1.98.0**), avec `rustfmt`, `clippy`, `llvm-tools-preview` et les cibles `wasm32-unknown-unknown`, `thumbv7em-none-eabihf` et Android.
- MSRV = version épinglée − 2 (aujourd'hui **1.96**). Elle est déclarée dans `rust-version` des deux workspaces et dans `geom/clippy.toml`, et vérifiée par le job `MSRV` de `geom-ci` (`cargo +1.96 check`).
- Édition **2024**, resolver **3**, qui tient compte de `rust-version` lors de la sélection des dépendances.
- Les fonctionnalités nightly ne sont jamais nécessaires. Elles ne peuvent apparaître que derrière la feature `nightly`, absente par défaut et non couverte par la promesse de stabilité.
- Mettre à jour la toolchain demande une PR qui modifie en même temps `rust-toolchain.toml`, les deux `rust-version`, `clippy.toml` et le job MSRV.

## Conséquences

- Builds reproductibles en local et en CI.
- `generic_const_exprs` est exclu : voir ADR-0003 pour le contournement.
- La SIMD passe par `core::arch` sous `cfg` ou par l'auto-vectorisation, et non par `std::simd`.
- Monter la MSRV est un changement visible : il est noté dans le CHANGELOG, mais n'est pas considéré comme cassant tant que la règle « stable − 2 » est respectée.
