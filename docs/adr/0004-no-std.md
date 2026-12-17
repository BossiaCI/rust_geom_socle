# ADR-0004 : `no_std` dès le départ

> **Summary (EN)** — Every kernel crate is `#![no_std]` with `extern crate alloc` from day one. `std` is a default feature; `libm` provides floating-point functions without `std`. CI builds for `thumbv7em-none-eabihf` (with and without `libm`) and `wasm32-unknown-unknown`.

- **Statut** : accepté (2026-12-17), déjà appliqué et vérifié en CI
- **Concerne** : tous les crates de `geom/`, sauf les crates de développement

## Contexte

La feuille de route repoussait `no_std` à la phase 11 (incohérence I6). Le rendre compatible après coup est coûteux : il faut remplacer les chemins `std::`, refaire les erreurs, gérer `sqrt` sans `std`, et revoir les collections. Les cibles visées comprennent le Web (wasm), des appareils embarqués (GNSS, capteurs) et les mobiles.

## Options envisagées

1. **`std` seulement** : le plus simple, mais l'embarqué est exclu pour de bon.
2. **`no_std` ajouté en phase 11** : le coût de migration est maximal.
3. **`no_std` + `alloc` dès J0** : un faible surcoût continu, vérifié par la CI.

## Décision

Option 3.

- Chaque crate du noyau commence par `#![no_std]` et `extern crate alloc;` dès qu'il alloue.
- Feature `std`, active par défaut, qui active `num-traits/std`.
- Feature `libm`, qui fournit `sqrt`, la trigonométrie, etc. sans `std`. Sans `std` ni `libm`, `Float` n'est pas disponible : les algorithmes qui l'exigent ne compilent pas, avec une erreur explicite, mais `Scalar`, `Real` et les prédicats restent utilisables.
- Seuls les chemins `core::` et `alloc::` sont acceptés, ce que vérifie le lint `clippy::std_instead_of_core`.
- La CI (job `no_std (thumbv7em) and Wasm`) compile `thumbv7em-none-eabihf` avec et sans `libm`, ainsi que `wasm32-unknown-unknown`.

## Conséquences

- Pas de `HashMap` de `std` dans le noyau. On utilise `BTreeMap`, ou des structures écrites à la main dans `geom-index`.
- Les erreurs implémentent `core::error::Error`, stable depuis Rust 1.81 (ADR-0009).
- Le parallélisme (`rayon`) n'est disponible que derrière une feature qui implique `std`.
- Les crates de développement (`geom-viz`, `geom-testkit`) et les applications peuvent utiliser `std` librement.
