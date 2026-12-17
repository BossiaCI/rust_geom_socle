# ADR-0012 : Bornes génériques

> **Summary (EN)** — No trait bounds on `struct`/`enum` definitions, only on `impl` blocks and functions. Frequent bound combinations get a named "alias" trait with a blanket impl (stable replacement for trait aliases). Compile times are measured with `cargo build --timings` at each milestone.

- **Statut** : proposé (2026-12-17), à accepter avant J1
- **Concerne** : tout le noyau

## Contexte

Une bibliothèque générique en `T` (scalaire) et en `N` (dimension) peut vite produire :

- des bornes répétées partout (`T: Float + ExactPredicates + Debug + Default`) ;
- des messages d'erreur de plusieurs écrans ;
- des temps de compilation qui explosent par monomorphisation.

Les alias de traits (`trait A = B + C;`) sont instables.

## Options envisagées

1. **Bornes sur les définitions de types** : chaque utilisation du type doit les répéter, même là où elles ne servent pas (`Clone`, `Debug`, etc.).
2. **Bornes seulement sur les `impl`**, avec des traits nommés pour les combinaisons fréquentes.

## Décision

Option 2.

- `struct Point<T, const N: usize> { coords: [T; N] }`, sans borne. Les bornes apparaissent sur `impl<T: Real, const N: usize> Point<T, N>`.
- Des « alias » stables, par un super-trait vide avec une implémentation générale :
  ```rust
  pub trait GeomFloat: Float + ExactPredicates + core::fmt::Debug {}
  impl<T: Float + ExactPredicates + core::fmt::Debug> GeomFloat for T {}
  ```
  Ces alias sont peu nombreux (au plus trois ou quatre), définis dans `geom-num` et réexportés par le `prelude`.
- Les méthodes très génériques et volumineuses délèguent à une fonction interne non générique (ou générique sur moins de paramètres) quand c'est possible, pour limiter la monomorphisation.
- `cargo build --timings` est lancé à chaque revue de jalon, et sa durée notée dans la rétrospective. Une dégradation de plus de 30 % d'un jalon à l'autre ouvre une issue `perf`.

## Conséquences

- Les types se dérivent facilement (`#[derive(Clone, Copy, Debug, PartialEq)]`, sans bornes parasites).
- Les messages d'erreur citent l'alias (`GeomFloat`) plutôt qu'une longue liste de traits.
