# ADR-0002 : Hiérarchie des types numériques et prédicats exacts

> **Summary (EN)** — Three-level trait hierarchy: `Scalar` (ring) ⊂ `Real` (field, `abs`) ⊂ `Float` (`sqrt`, trigonometry, `epsilon`). Geometric predicates are exact through a separate `ExactPredicates` trait: Shewchuk adaptive arithmetic for `f64`, exact promotion to `f64` for `f32`, `i128` arithmetic over a documented input range for integers, and rationals behind the `exact` feature.

- **Statut** : proposé (2026-12-17), à accepter avant J1
- **Concerne** : `geom-num`, puis tous les crates du noyau

## Contexte

La feuille de route parlait à la fois de « `Scalar` (f32, f64, rationnels) » et de « `Scalar`/`Float` », sans plus de précision (incohérence I4 de `PLAN.md`). Or :

- les rationnels n'ont pas de `sqrt` ;
- les entiers n'ont pas de division exacte ;
- les prédicats robustes de Shewchuk ne sont valides que pour des flottants IEEE double précision.

Les algorithmes de topologie (enveloppe convexe, triangulation, booléens) ne doivent jamais prendre une mauvaise décision d'orientation. Les constructions (intersections, distances) peuvent, elles, être approchées.

## Options envisagées

1. **Un seul trait `Float`** : simple, mais exclut les entiers et les rationnels, utiles en tests et en CAO.
2. **Un trait par opération** (style `num-traits` brut) : très souple, mais des bornes illisibles dans tout le code.
3. **Trois niveaux, plus un trait de prédicats séparé** : chaque algorithme demande le niveau minimal dont il a besoin.

## Décision

Option 3.

| Trait | Contenu | Types visés |
|---|---|---|
| `Scalar` | `Copy`, `PartialOrd`, `+ − ×`, négation, `zero`, `one` | `i32`, `i64`, `f32`, `f64`, rationnels |
| `Real: Scalar` | division, `abs`, `min`, `max` | `f32`, `f64`, rationnels |
| `Float: Real` | `sqrt`, trigonométrie, `epsilon`, `is_finite` (via `num-traits`, avec `std` ou `libm`) | `f32`, `f64` |
| `ExactPredicates` | `orient2d`, `orient3d`, `incircle`, `insphere`, qui renvoient un signe exact | voir ci-dessous |

Implémentations de `ExactPredicates` :

- **f64** : arithmétique adaptative de Shewchuk, avec un filtre rapide puis un calcul exact par expansions. Objectif : 5 ns ou moins pour le chemin rapide d'`orient2d`.
- **f32** : promotion en f64, qui est exacte, puis prédicat f64. Le résultat est donc exact.
- **Entiers** : calcul en `i128`. Chaque prédicat documente son domaine d'entrée exact ; par exemple, `orient2d` sur `i64` est exact pour |coordonnée| ≤ 2⁶². Hors de ce domaine, un `debug_assert!` se déclenche, et des variantes `checked_*` renvoient `None`.
- **Rationnels** (`num-rational`), derrière la feature `exact` : calcul exact direct. La dépendance sera ajoutée à la liste blanche de `scripts/check-layers.py` au moment de sa mise en œuvre.

## Conséquences

- Les bornes restent lisibles (`T: Float + ExactPredicates`), à l'aide des alias de l'ADR-0012.
- Pas de prédicats robustes « à epsilon » : les tolérances (ADR-0006) ne servent qu'aux constructions.
- À vérifier en J1 :
  - tests de Shewchuk sur des cas quasi colinéaires générés (proptest) ;
  - comparaison avec un calcul rationnel ;
  - benchmark `criterion` d'`orient2d`, avec la machine de référence notée dans cet ADR.
