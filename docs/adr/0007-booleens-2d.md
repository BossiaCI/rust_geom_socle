# ADR-0007 : Algorithme des opérations booléennes 2D

> **Summary (EN)** — 2D boolean operations (union, intersection, difference, symmetric difference) use the Martínez–Rueda–Feito (2013) sweep algorithm on a planar graph, with exact predicates and an optional JTS-style `PrecisionModel` (floating or fixed grid with snap rounding). Weiler–Atherton and Greiner–Hormann are rejected because of degenerate cases.

- **Statut** : accepté (2026-12-19)
- **Concerne** : `geom-algo`, `geom-topo`

## Contexte

La feuille de route hésitait entre « Martinez-Rueda ou Vatti » et « Martinez-Rueda ou Weiler-Atherton » (incohérence I11). Les booléens sont le cœur du SIG (découpage, intersection de couches) et la principale source de bugs de robustesse : arêtes superposées, sommets qui se touchent, trous, auto-intersections.

## Options envisagées

1. **Weiler-Atherton** : simple à comprendre, mais fragile dès qu'il y a des dégénérescences (sommets sur une arête, arêtes confondues).
2. **Greiner-Hormann** : rapide, mais les dégénérescences demandent une perturbation, ce qui fausse le résultat.
3. **Vatti** (utilisé par Clipper) : robuste et éprouvé, mais pensé pour les coordonnées entières et complexe à écrire à la main.
4. **Martínez-Rueda-Feito (2013)** : balayage en O((n + k) log n), qui gère les trous, les multipolygones et les arêtes confondues. Il est publié avec une description détaillée, ce qui convient à l'objectif d'apprentissage.
5. **Noding + graphe d'overlay** (JTS OverlayNG) : le plus général, mais un chantier important. On le garde en réserve.

## Décision

Option 4.

- Martínez-Rueda-Feito sur le graphe planaire de `geom-topo`, avec les prédicats exacts de l'ADR-0002.
- `PrecisionModel` à la manière de JTS :
  - `Floating` : pas de grille, chaque nouveau point est arrondi au nombre flottant proche. Si les arrondis créent encore des croisements après 8 passes, tous les points sont arrondis sur une grille très fine ;
  - `Fixed { scale }` : arrondi des sommets construits sur une grille (snap rounding), ce qui garantit des sorties valides.
- Validation :
  - jeux de tests XML de JTS, téléchargés en CI sans être copiés dans le dépôt (ADR-0010) ;
  - propriétés vérifiées par proptest, par exemple aire(A ∪ B) = aire(A) + aire(B) − aire(A ∩ B) et validité OGC des sorties.

## Conséquences

- Le DE-9IM et le buffer (J6) réutilisent le même graphe planaire.
- Si le taux d'échec sur les tests JTS reste supérieur à 1 % à la fin de J6, on réexamine l'option 5 dans un nouvel ADR.
