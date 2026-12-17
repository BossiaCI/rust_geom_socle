# ADR-0009 : Gestion des erreurs

> **Summary (EN)** — One `#[non_exhaustive]` error enum per kernel crate, with hand-written `Display` and `core::error::Error` impls (no `thiserror` in the kernel, to keep its dependency list minimal). No panics in the public API: fallible operations return `Result` or `Option`; internal invariants use `debug_assert!`. Applications may use `thiserror` and `anyhow`.

- **Statut** : proposé (2026-12-17), à accepter avant J1
- **Concerne** : tous les crates de `geom/` ; les applications pour la partie qui les concerne

## Contexte

`PLAN.md` proposait `thiserror`. Mais la liste blanche des dépendances du noyau (`scripts/check-layers.py`, ADR-0013) se limite à `num-traits` et `libm`. Depuis Rust 1.81, `core::error::Error` est stable, ce qui rend `thiserror` inutile pour la compatibilité `no_std`. Une bibliothèque qui panique sur une entrée invalide (polygone non fermé, matrice singulière) est inutilisable dans un serveur SIG ou une application mobile.

## Options envisagées

1. **Une erreur globale pour tout `geom`** : couplage entre crates, et des variantes sans rapport avec l'appel.
2. **Une erreur par crate, via `thiserror`** : concis, mais une dépendance de plus dans le noyau.
3. **Une erreur par crate, écrite à la main** : une vingtaine de lignes par crate, et aucune dépendance.

## Décision

Option 3.

- Dans chaque crate, un `pub enum Error` marqué `#[non_exhaustive]`, avec des variantes porteuses de contexte (indices, dimensions) mais sans `String` quand c'est possible (`no_std`).
- `impl core::fmt::Display` et `impl core::error::Error`, écrits à la main. Les conversions entre crates passent par `From`, avec `source()`.
- Pas de `panic!`, `unwrap` ou `expect` dans l'API publique : les lints `clippy::panic`, `unwrap_used` et `expect_used` sont déjà activés, et autorisés seulement dans les tests.
- Les constructeurs qui valident renvoient `Result`. Pour la performance, des variantes `new_unchecked` ont un contrat documenté et sont vérifiées par `debug_assert!`.
- Les opérations sans résultat défini renvoient `Option` (centroïde d'une géométrie vide, inverse d'une matrice singulière).
- Les applications (`apps/`) peuvent utiliser `thiserror` et `anyhow`.

## Conséquences

- Le noyau reste sans dépendance superflue, et ses erreurs sont stables (non exhaustives).
- Il faudra relire les variantes d'erreur à chaque jalon : elles font partie de l'API publique.
