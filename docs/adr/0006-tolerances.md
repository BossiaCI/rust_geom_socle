# ADR-0006 : Gestion des tolérances

> **Summary (EN)** — No global epsilon. A `Tolerance<T> { abs, rel }` value is passed explicitly to constructions and comparisons that need it; predicates never take one because they are exact (ADR-0002). `Tolerance::default()` gives documented defaults per type.

- **Statut** : accepté (2026-12-18)
- **Concerne** : `geom-num`, puis tous les crates du noyau

## Contexte

Un epsilon global (style `const EPS: f64 = 1e-9`) a trois défauts :

- il ne convient à aucune échelle : des mètres en UTM, des degrés en WGS84, des millimètres en CAO ;
- il rend les résultats dépendants d'un état caché ;
- il pousse à écrire des prédicats « à epsilon », qui ne sont pas transitifs et cassent la topologie.

## Options envisagées

1. **Epsilon global constant** : rejeté.
2. **Epsilon global configurable** (état statique) : pas de bonne valeur pour `no_std` ni pour le multi-thread, et des effets à distance.
3. **Valeur de tolérance explicite** passée aux fonctions qui en ont besoin.

## Décision

Option 3.

- `Tolerance<T> { abs: T, rel: T }` dans `geom-num`, avec `approx_eq(a, b, tol)` qui teste |a − b| ≤ max(abs, rel × max(|a|, |b|)).
- `Tolerance::default()` donne des valeurs par défaut documentées : `abs = 0`, `rel = 2⁻⁴⁰` pour f64 et `2⁻¹⁸` pour f32 (valeurs fixées en J1). Comparer à zéro demande donc une tolérance absolue explicite.
- Les **prédicats** (orientation, position dans un cercle) ne prennent **jamais** de tolérance : ils sont exacts.
- Les **constructions** et les **comparaisons de résultats** (fusion de sommets proches, simplification, égalité approchée) prennent une tolérance explicite. Les variantes sans tolérance utilisent `Tolerance::default()`.
- L'arrondi sur grille des booléens relève du `PrecisionModel` (ADR-0007), pas de `Tolerance`.

## Conséquences

- Les signatures sont un peu plus longues, mais le comportement est reproductible et local.
- Les tests de propriétés peuvent faire varier les tolérances.
- Les applications (SIG) exposent la tolérance dans l'interface, dans l'unité de la couche.
