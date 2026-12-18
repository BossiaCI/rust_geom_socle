# ADR-0002 : Hiérarchie des types numériques et prédicats exacts

> **Summary (EN)** — Three-level trait hierarchy of `Copy` types: `Scalar` (ring) ⊂ `Real` (field, `abs`) ⊂ `Float` (`sqrt`, trigonometry, `epsilon`), for `i32`, `i64`, `f32` and `f64`. Geometric predicates are exact through a separate `ExactPredicates` trait, each on a documented input domain. Public predicates are checked: they return `None` outside the domain (NaN, infinities, extreme exponent ranges), never an arbitrary sign; `*_unchecked` variants serve algorithms that validated their inputs once: Shewchuk adaptive arithmetic for `f64` (no underflow or overflow), exact promotion to `f64` for `f32`, `i128` arithmetic for integers. Arbitrary-precision rationals (`BigRational`, not `Copy`) are not scalars: behind the `exact` feature they only back exact computations internally.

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
| `Scalar` | `Copy`, `PartialOrd`, `+ − ×`, négation, `zero`, `one` | `i32`, `i64`, `f32`, `f64` |
| `Real: Scalar` | division, `abs`, `min`, `max` | `f32`, `f64` |
| `Float: Real` | `sqrt`, trigonométrie, `epsilon`, `is_finite` (via `num-traits`, avec `std` ou `libm`) | `f32`, `f64` |
| `ExactPredicates` | `orient2d`, `orient3d`, `incircle`, `insphere`, qui renvoient un signe exact | voir ci-dessous |

`Copy` est exigé dès `Scalar` : les algorithmes copient les coordonnées sans `clone()` ni allocation, ce qui compte pour la performance et pour `no_std`.

Implémentations de `ExactPredicates`. Chaque prédicat documente son **domaine d'entrée**, sur lequel le signe renvoyé est exact. Conformément à l'ADR-0009 (pas de panique dans l'API publique) :

- les prédicats publics sont **vérifiés** : `orient2d(a, b, c) -> Option<Orientation>`, qui renvoie `None` hors domaine (NaN, infini, plage d'exposants extrême), jamais un signe arbitraire ;
- les variantes `orient2d_unchecked`, etc. servent aux algorithmes qui ont validé leurs entrées une fois, à la construction des géométries. Leur contrat est documenté et vérifié par `debug_assert!`, comme les constructeurs `new_unchecked` de l'ADR-0009. Le coût de la vérification n'est donc payé qu'une fois par géométrie, et pas à chaque appel.
- le domaine est exprimé **coordonnée par coordonnée**, et non sur les différences entre points. Des géométries validées séparément restent donc dans le domaine quand un algorithme les combine (booléens, overlay, index), sans revalidation conjointe.

Par type :

- **f64** : arithmétique adaptative de Shewchuk, avec un filtre rapide puis un calcul exact par expansions. Ce calcul n'est exact que si aucun produit intermédiaire ne déborde ni ne tombe dans les dénormaux : par exemple, `orient2d((0, 0), (2⁻¹⁰⁷⁴, 0), (0, 2⁻¹⁰⁷⁴))` vaut 2⁻²¹⁴⁸ > 0, qui s'arrondit à 0 en f64. Le domaine est défini par coordonnée : chaque coordonnée est nulle ou vérifie 2^emin ≤ |x| ≤ 2^emax, avec emin et emax qui dépendent du degré du prédicat. Cela borne aussi les différences : deux flottants de magnitude au moins 2^emin sont multiples de 2^(emin − 52), donc leur différence non nulle vaut au moins 2^(emin − 52). Les valeurs d'emin et d'emax sont calculées et documentées en J1. Il couvre très largement les coordonnées géographiques, métriques et de CAO usuelles. Objectif : 5 ns ou moins pour le chemin rapide d'`orient2d`.
- **f32** : promotion en f64, qui est exacte, puis prédicat f64. Le domaine f64 s'applique. Il contient toutes les valeurs f32 finies pour `orient2d` (les produits restent entre environ 2⁻²⁹⁸ et 2²⁵⁸) ; à confirmer pour chaque prédicat en J1.
- **Entiers** : calcul en `i128`. Par exemple, `orient2d` sur `i64` est exact pour |coordonnée| ≤ 2⁶².

**Rationnels.** Un `Ratio<i128>` de taille fixe déborde : `orient2d((0, 0), (2¹⁰⁰, 0), (0, 2¹⁰⁰))` demande 2²⁰⁰. Seul `BigRational` (précision arbitraire) est exact sans condition, mais il n'est pas `Copy` et ne peut donc pas être un `Scalar`. Les rationnels ne font donc **pas** partie de la hiérarchie. Derrière la feature `exact`, `BigRational` (`num-rational` et `num-bigint`) sert seulement de moteur interne aux calculs exacts : tests de référence des prédicats, puis constructions exactes si l'arrondi sur grille (ADR-0007) ne suffit pas. Ces dépendances seront ajoutées à la liste blanche de `scripts/check-layers.py` au moment de leur mise en œuvre. Si un jour des algorithmes doivent être génériques sur des types non `Copy`, ce sera l'objet d'un nouvel ADR.

## Conséquences

- Les bornes restent lisibles (`T: Float + ExactPredicates`), à l'aide des alias de l'ADR-0012.
- Pas de prédicats robustes « à epsilon » : les tolérances (ADR-0006) ne servent qu'aux constructions.
- À vérifier en J1 :
  - tests de Shewchuk sur des cas quasi colinéaires générés (proptest) ;
  - comparaison avec un calcul en `BigRational` ;
  - cas aux limites du domaine (dénormaux, très grandes valeurs, NaN) : `None` pour les prédicats vérifiés ;
  - benchmark `criterion` d'`orient2d`, avec la machine de référence notée dans cet ADR.
