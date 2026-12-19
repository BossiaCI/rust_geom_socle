# Plan détaillé : noyau géométrique Rust (`geom`)

Ce plan part de « Bibliothèque de géométrie en Rust — feuille de route complète » (8 déc. 2026). Il garde sa vision et ses principes. Il corrige les incohérences relevées, tranche les décisions laissées ouvertes et réordonne les phases pour que le premier livrable utile (2D compatible SIG) soit atteignable vers le 9e ou 10e mois.

---

## 1. Analyse de la feuille de route

### 1.1 Points forts à conserver

- Vision claire : un seul noyau pour trois produits, avec un tableau qui relie chaque produit à ses besoins.
- Bons principes : correction d'abord, abstraction à coût nul, interopérabilité par conversions.
- Architecture en couches avec des dépendances orientées vers l'intérieur. Le cœur ne dépend d'aucun format.
- Séparation entre prédicats et constructions, robustesse prévue dès la phase 1.
- Stratégie de tests complète : unitaires, propriétés, référence JTS/GEOS, fuzzing, snapshots, doctests.
- Bibliographie et code de référence pertinents.

### 1.2 Incohérences et lacunes

| # | Constat | Où | Conséquence | Correction proposée |
|---|---|---|---|---|
| I1 | Le premier livrable « 2D compatible SIG » est annoncé au 8e mois, mais le R-tree est en phase 8 et WKT/GeoJSON en phase 9 (vers les mois 14 à 17). | Calendrier, phases 8 et 9 | Livrable impossible dans l'ordre actuel. | Avancer les index 2D et les formats texte et binaire 2D juste après les algorithmes 2D de base (J5). |
| I2 | `geom-algo` dépend de `geom-topo`, mais la topologie arrive en phase 6, après les booléens et DE-9IM (phase 4). Or l'overlay et DE-9IM ont besoin d'un graphe planaire. | Crates, phases 4 et 6 | Dépendance circulaire dans le temps. | Découper `geom-topo` : un graphe planaire 2D minimal en J6, la DCEL et les maillages complets en J9. |
| I3 | `Transform<T, N>` affine en coordonnées homogènes demande `Matrix<T, N+1, N+1>`, ce qui exige `generic_const_exprs` (instable). | Phase 2, types transverses | Ne compile pas en Rust stable. | Stocker la partie affine sous forme `(Matrix<T,N,N>, Vector<T,N>)` ; la transformation projective prend un paramètre `M` explicite, vérifié par une assertion `const`. Voir ADR-003. |
| I4 | « Trait `Scalar` (f32, f64, puis rationnels exacts) » et « `Scalar`/`Float` » : les rationnels n'ont pas de `sqrt` et les prédicats de Shewchuk sont calibrés pour f64. | Phase 1, `geom-num` | Hiérarchie de traits mal définie, prédicats faux en f32. | Hiérarchie à trois niveaux `Scalar` → `Real` → `Float`. Prédicats robustes en f64 (f32 promu en f64), exacts sur entiers (i64 calculé en i128). Voir ADR-002. |
| I5 | `std::simd` n'existe qu'en nightly. | Prérequis Rust, phase 11 | Bloque la compilation stable. | `wide` ou intrinsèques derrière la feature `simd` ; `std::simd` seulement derrière la feature `nightly`. |
| I6 | `no_std` est repoussé à la phase 11. | Phase 11 | L'adapter après coup est coûteux (`Vec`, `sqrt`, erreurs). | `#![no_std]` + `alloc` dès J0, `libm` derrière une feature. Voir ADR-004. |
| I7 | « Aucune allocation dans les types de base », alors que `Polygon` contient des `Vec`. | Principes | Ambiguïté. | Les primitives à taille fixe sont `Copy` et n'allouent pas. Les géométries composites allouent, de façon explicite. |
| I8 | Les phases 7, 9, 10 et 11 n'ont pas de critère de sortie, alors que la règle impose « critères de sortie atteints ». | Phases | Pas de point d'arrêt objectif. | Critères mesurables pour chaque jalon (§4). |
| I9 | Sortie de la phase 4 : « résultats identiques à GEOS/JTS ». En flottant, les sommets construits diffèrent légèrement. | Phase 4 | Critère inatteignable. | Comparer après normalisation, par égalité topologique (matrice DE-9IM `T*F**FFF*`) ou à une tolérance près, avec un taux de réussite cible. |
| I10 | Sortie de la phase 8 : « O(log n) mesurées sur 10 M points ». Une complexité ne se mesure pas sur un seul point. | Phase 8 | Critère flou. | Courbe de mise à l'échelle de 10⁴ à 10⁷ points, plus un ratio de performance face à `rstar`. |
| I11 | Booléens 2D : « Martinez-Rueda ou Vatti » dans les phases, « Martinez-Rueda ou Weiler-Atherton » dans le tableau. | Phase 4, tableau des algorithmes | Choix non tranché et incohérent. | Martinez-Rueda-Feito, avec arrondi sur grille. Weiler-Atherton est écarté (ne gère pas bien les dégénérescences). Voir ADR-007. |
| I12 | `Feature` (géométrie + attributs) figure dans le catalogue du noyau. | Catalogue | Contredit « le noyau ne connaît pas les formats ni les données métier ». | Déplacer `Feature` vers `geom-io` ou la couche SIG. |
| I13 | Pas de coordonnées Z/M au sens OGC. `M` (mesure) n'est pas une dimension spatiale. | Catalogue SIG | Pertes de données à l'import de fichiers SIG réels. | Ajouter un type de coordonnée SIG `Coord { xy, z: Option, m: Option }` dans `geom-io` ou `geom-geo`. Le cœur reste en `Point<T, N>`. Voir ADR-005. |
| I14 | « UTM zones 28 à 38 couvrent l'Afrique subsaharienne ». | Extension SIG | Inexact : le continent s'étend jusqu'à la zone 39 (Corne de l'Afrique), le Cap-Vert est en zones 26 et 27, Maurice et les Seychelles en zone 40. | Couvrir les zones 26 à 40. Ajouter les datums historiques africains (Clarke 1880, Arc 1950, Adindan, Minna…) et les transformations de Helmert. |
| I15 | La dimension N est voulue « dès la phase 1 », mais un modeleur nD où l'utilisateur choisit la dimension à l'exécution ne peut pas reposer uniquement sur les const generics. | Modeleur nD | Impasse en phase 10. | Ajouter une variante à dimension dynamique `PointD<T>` / `VectorD<T>`, en plus de la variante statique. Voir ADR-003. |
| I16 | Les prédicats exacts nD (orientation et insphere en dimension N) ne sont prévus nulle part. `insphere` apparaît dans le tableau des algorithmes mais pas en phase 1. | Phases 1 et 10 | Delaunay 3D et nD ne seront pas robustes. | `insphere` en J8, prédicats nD (déterminant exact par expansions ou rationnels) en J11. |
| I17 | `#[derive(PartialEq)]` sur `Point` alors que la règle dit « ne jamais comparer avec `==` ». Pas de `Eq`/`Hash` en flottant, ce qui gêne les tables de hachage et la déduplication. | Squelette de type | Tension non documentée. | `PartialEq` reste l'égalité bit à bit, documentée comme telle. `approx_eq` sert aux comparaisons géométriques. `TotalOrd`/`Hash` passent par un wrapper `OrderedFloat`. |
| I18 | `Area<T>` renvoie `T`. Sur des coordonnées entières, une aire vaut souvent un demi-entier et peut déborder. | Squelette de type | Résultat faux pour `i32`/`i64`. | Type associé `type Output` (par exemple `i64 → i128` pour l'aire doublée, ou `f64`). |
| I19 | `Polygon::new` « garantit un anneau fermé », mais la validité OGC (absence d'auto-intersection) coûte O(n log n). | Principes | Constructeur coûteux ou invariant incomplet. | Deux niveaux : `Polygon::new` vérifie les invariants bon marché (fermeture, au moins 4 sommets), `polygon.validate()` vérifie la validité OGC complète et renvoie un rapport. |
| I20 | Le périmètre (CSG 3D robuste, B-Rep, NURBS, STEP/IGES, Karney, MVT, H3, Delaunay nD, FFI, Wasm…) représente plusieurs années-personnes. GEOS, CGAL et OpenCascade représentent des décennies de travail. | Calendrier | Les 20 mois ne suffisent pas pour tout. | Le périmètre est fixé ci-dessous (§5) : ce qui est garanti et ce qui est reporté. |
| I21 | Le schéma du calendrier (« 4 étapes, 3 critères ») n'est pas relié aux 12 phases. | Calendrier | Suivi impossible. | Correspondance explicite au §4.0. |
| I22 | Licences non traitées : GEOS est sous LGPL, CGAL sous GPL/LGPL, les tests JTS sous EPL/EDL. | Tests de référence | Risque juridique si les fichiers de test sont copiés dans le dépôt. | ADR-010 : licence MIT/Apache-2.0 pour le projet, jeux de référence téléchargés en CI et non vendorisés, sauf licence compatible. |

### 1.3 Risques majeurs

1. **Booléens 2D robustes** : c'est le chantier le plus difficile du projet. Prévoir 3 mois et une limite de temps stricte.
2. **Dérive du périmètre** : chaque produit tire la bibliothèque dans sa direction.
3. **Généricité excessive** : des bornes de traits trop complexes nuisent à la lisibilité, aux temps de compilation et aux messages d'erreur.
4. **Fatigue sur un projet long et en solo** : il faut des livrables visibles régulièrement (exports SVG, crate publiée).

---

## 2. Décisions d'architecture à trancher en J0 (ADR)

Chaque décision est consignée dans `docs/adr/NNNN-titre.md` (contexte, options, décision, conséquences). Index et statuts : [`docs/adr/README.md`](adr/README.md). Le tableau ci-dessous résume ; en cas d'écart, l'ADR fait foi.

| ADR | Sujet | Décision proposée |
|---|---|---|
| 001 | Toolchain et MSRV | Rust stable uniquement (MSRV = stable − 2 versions), édition 2024. Nightly seulement derrière la feature `nightly`. |
| 002 | Hiérarchie numérique | `Scalar` (anneau : `+ − ×`, `zero`, `one`, `Copy`, `PartialOrd`) ⊂ `Real` (division, `abs`) ⊂ `Float` (`sqrt`, trigonométrie, `epsilon`). Types visés, tous `Copy` : `i32`/`i64` (`Scalar`), `f32`/`f64` (`Float`). Trait `ExactPredicates` implémenté pour f64 (Shewchuk), f32 (promu en f64) et les entiers (i128 pour `orient2d`, f64 exact jusqu'à 2⁵³ pour les autres), chacun sur un domaine d'entrée documenté (prédicats publics vérifiés qui renvoient `None` hors domaine, variantes `*_unchecked`). `BigRational` (non `Copy`) hors hiérarchie, comme moteur interne des calculs exacts (feature `exact`). |
| 003 | Dimension | Statique : `Point<T, const N>`, `Vector<T, N>`, `Matrix<T, R, C>` avec stockage `[T; N]`. Affine : `Affine<T, N> { linear: Matrix<T,N,N>, translation: Vector<T,N> }`. Projective : `Projective<T, N, const M: usize>` avec `const { assert!(M == N + 1) }`. Dynamique : `PointD<T>`, ajouté en J11 (stockage choisi à J11, sans dépendance `smallvec`). |
| 004 | `no_std` | `#![no_std]` + `extern crate alloc` dans tous les crates du cœur. Feature `std` par défaut. Feature `libm` pour les fonctions mathématiques sans `std`. |
| 005 | Coordonnées SIG | Le cœur ne manipule que des `Point<T, N>`. Z et M sont gérés dans `geom-io`/`geom-geo` par `GeoCoord<T>` et des conversions. |
| 006 | Gestion des tolérances | Pas d'état global. `Tolerance<T> { abs, rel }` est passé explicitement aux constructions. Les prédicats n'en ont pas besoin puisqu'ils sont exacts. Valeur par défaut `Tolerance::default()`. |
| 007 | Booléens 2D | Martinez-Rueda-Feito (2013) sur un graphe planaire, avec arrondi sur grille optionnel (`PrecisionModel` à la manière de JTS : flottant ou grille fixe). |
| 008 | Polymorphisme | `enum Geometry<T>` `#[non_exhaustive]` pour les collections hétérogènes (2D en premier). `dyn Trait` seulement aux frontières (FFI, plugins). |
| 009 | Erreurs | Une erreur par crate, `#[non_exhaustive]`, avec `Display` et `core::error::Error` écrits à la main (pas de `thiserror` dans le noyau). Aucun `panic!` dans l'API publique ; `debug_assert!` autorisé en interne. |
| 010 | Licence et références | Noyau en MIT OR Apache-2.0 ; applications en AGPL-3.0-only avec double licence commerciale ; édition entreprise propriétaire (détail dans `docs/adr/0010-licences-et-editions.md`). Jeux de tests JTS/GEOS récupérés par script en CI, non copiés dans le dépôt. |
| 011 | Interopérabilité | `From`/`Into` avec `mint` dans `geom-linalg` (feature `mint`) ; traits d'extension vers `geo-types`, `nalgebra` et `glam` dans `geom-io`, chacun derrière sa feature (la règle des orphelins interdit `From` entre deux types externes). |
| 012 | Bornes génériques | Pas de borne de trait sur les définitions de `struct`, seulement sur les `impl`. Alias de traits pour les combinaisons fréquentes. |

---

## 3. Architecture révisée

### 3.1 Crates

| Crate | Rôle | Dépend de | Jalon |
|---|---|---|---|
| `geom-num` | `Scalar`/`Real`/`Float`, `Tolerance`, `approx_eq`, prédicats exacts (orient2d/3d, incircle, insphere ; nD plus tard) | `num-traits` | J1 |
| `geom-linalg` | `Point`, `Vector`, `Matrix`, `Quaternion`, `Affine`, `Projective`, décompositions | `geom-num` | J2 |
| `geom-core` | Primitives et formes, `Aabb`, `enum Geometry`, traits de mesure (`Area`, `Length`, `Centroid`, `BoundingBox`…), maillage indexé minimal `IndexedMesh` (sommets + triangles) | `geom-num`, `geom-linalg` | J3, puis J8 |
| `geom-topo` | **J6** : graphe planaire 2D (overlay). **J9** : DCEL / demi-arêtes, maillages polygonaux, vérification de variété, puis B-Rep simple | `geom-core` | J6, J9 |
| `geom-algo` | Mesures avancées, intersections, enveloppes, simplification, triangulations, booléens, buffer, DE-9IM | `geom-core`, `geom-topo`, `geom-index` | J4, J6, J8 |
| `geom-index` | Trait `SpatialIndex`, R-tree STR, k-d tree, quadtree/octree, BVH, grille, Z-order/Hilbert | `geom-core` | J5, J8 |
| `geom-curves` | Bézier, B-splines, NURBS ; la tessellation produit un `IndexedMesh` | `geom-core` | J10 |
| `geom-geo` | Ellipsoïdes, datums, Helmert, projections, géodésie (haversine, Vincenty, Karney) | `geom-core` | J7 |
| `geom-io` | WKT, WKB, GeoJSON (puis FlatGeobuf/MVT), OBJ/STL/glTF ; `Feature`, `GeoCoord` ; conversions vers l'écosystème. Une feature par format. | toutes, derrière des features | J3 (WKT de test), J5, J7, J9 |
| `geom` | Façade, `prelude`, API stable | toutes | J3 et suivants |
| `geom-viz` (dev) | Export SVG et glTF pour les exemples et le débogage visuel ; non publié dans la façade | `geom-core` | J3 |
| `geom-testkit` (dev) | Générateurs `proptest`, lecteur des tests XML JTS, comparaison normalisée | `geom-core`, `geom-io` | J3, J6 |

Changements par rapport à la feuille de route :

- `geom-algo` dépend désormais de `geom-index`. Les intersections et l'overlay en ont besoin.
- `geom-curves` ne dépend plus de `geom-topo`, grâce à `IndexedMesh` placé dans `geom-core`.
- Deux nouveaux crates de développement, `geom-viz` et `geom-testkit`.

### 3.2 Graphe de dépendances (aucun cycle)

```
geom-num ← geom-linalg ← geom-core ← geom-index ← geom-algo
                             ↑   ↖ geom-topo ↗        ↑
                             ├── geom-curves          │
                             ├── geom-geo             │
                             └──────── geom-io ───────┘  (features)
                                          ↑
                                        geom (façade)
```

Règle vérifiée en CI : un test (par exemple `cargo-deny` avec des règles `bans`, ou un script sur `cargo metadata`) interdit toute arête non prévue.

### 3.3 Features Cargo (convention)

`std` (par défaut), `libm`, `serde`, `rayon`, `simd`, `nightly`, `exact` (rationnels), `wkt`, `wkb`, `geojson`, `obj`, `stl`, `gltf`, `geo-types`, `nalgebra`, `glam`, `mint`.

---

## 4. Jalons détaillés

### 4.0 Correspondance avec les 4 étapes du calendrier

| Étape | Jalons | Mois (estimation) | Critère de passage |
|---|---|---|---|
| **A : Fondations** | J0, J1, J2 | M1 à M3 | Prédicats exacts validés, algèbre linéaire validée par propriétés |
| **B : 2D et SIG** (premier livrable) | J3 à J7 | M3 à M11 | Version `0.1` publiée sur crates.io : 2D OGC, booléens, DE-9IM, R-tree, WKT/WKB/GeoJSON, projections africaines |
| **C : 3D** | J8, J9, J10 | M11 à M17 | Pipeline OBJ → opérations → glTF valide, BVH, NURBS |
| **D : nD et performance** | J11, J12 | M17 à M20 | Quickhull et Delaunay nD, cible `no_std` + Wasm, benchmarks suivis en CI |

Base de calcul : 12,5 h par semaine. Total d'environ 76 semaines de travail, soit environ 950 h, avec une marge de 15 % qui mène à 20 mois.

> Ces mois valent si l'on travaille uniquement sur le noyau. Dans le programme complet (PLAN-GLOBAL.md), les étapes C et D sont décalées : on les reprend après les premières versions de l'application de cartes et du SIG (J8 à J10 de M23 à M28, J11 de M36 à M38).

---

### J0 : Outillage (2 semaines, M1)

**Tâches**
- Workspace Cargo avec les crates vides, `rust-toolchain.toml` et la MSRV, `#![no_std]` posé partout.
- CI : `fmt --check`, `clippy --all-targets --all-features -D warnings`, `test` (feature `std`, puis `--no-default-features`), `cargo-llvm-cov`, `cargo deny` (licences et graphe), `cargo doc -D warnings`, compilation `wasm32-unknown-unknown` (le Wasm est vérifié dès le départ, pour pas cher).
- Lints d'espace de travail (`[workspace.lints]`) : `unsafe_code = "deny"` par défaut, `missing_docs = "warn"`.
- Modèles : `README`, `CHANGELOG.md` (Keep a Changelog), `CONTRIBUTING`, `docs/adr/0000-modele.md`, ADR 001 à 012 rédigés.
- Squelette de benchmarks `criterion` et dossier `fuzz/`.

**Critères de sortie**
- Un commit vide passe la CI en moins de 5 minutes, avec le cache activé.
- `cargo build --no-default-features --target wasm32-unknown-unknown` passe.
- ADR 001 à 012 rédigés. Ceux qui ne sont pas encore appliqués restent « proposés » et sont acceptés au plus tard au jalon indiqué dans `docs/adr/README.md`.

---

### J1 : Scalaires, tolérances, prédicats (5 semaines, M1 et M2)

**Tâches**
1. Traits `Scalar`, `Real`, `Float` et leurs implémentations (i32, i64, f32, f64). `BigRational` reste hors hiérarchie (ADR-0002).
2. `Tolerance<T>`, `approx_eq(a, b, tol)` (absolu OU relatif), `ulps_eq`.
3. Arithmétique d'expansion (Shewchuk) : `two_sum`, `two_product` (via FMA si disponible), `grow_expansion`, `scale_expansion`, `compress`.
4. Prédicats adaptatifs en f64 : `orient2d`, `orient3d`, `incircle` (filtre rapide, puis adaptatif, puis exact). `insphere` est prévu en J8.
5. Prédicats exacts sur entiers, derrière le même trait `ExactPredicates`, avec domaines d'entrée (prédicats publics vérifiés, variantes `*_unchecked` pour les entrées déjà validées) ; référence en entiers de taille arbitraire pour les tests (`num-bigint`, dépendance de développement).
6. Sortie typée `enum Orientation { CounterClockwise, Clockwise, Collinear }`.
7. Gestion explicite des NaN et des infinis : `Result` ou un état dédié, jamais un signe arbitraire.

**Tests**
- Grille de Shewchuk : 256 × 256 perturbations d'un ulp autour d'un point presque colinéaire. Le signe doit être identique à celui du calcul rationnel exact.
- Propriétés : `orient2d(a,b,c) == -orient2d(b,a,c)`, invariance par permutation circulaire, invariance par translation entière.
- Comparaison différentielle avec le crate `robust` (en dépendance de développement uniquement).

**Critères de sortie**
- 0 désaccord avec le calcul rationnel exact sur 10⁷ cas aléatoires et dégénérés.
- Chemin rapide d'`orient2d` à 5 ns ou moins par appel (`criterion`, machine de référence notée dans l'ADR).
- 100 % de couverture des lignes de `geom-num::predicates`.

---

### J2 : Algèbre linéaire (5 semaines, M2 et M3)

**Tâches**
1. `Vector<T, N>` : opérateurs, `dot`, `norm`, `norm_squared`, `normalize() -> Option<UnitVector>`, `cross` (3D seulement, via `impl` sur `Vector<T, 3>`), `perp` en 2D.
2. `Point<T, N>` : `Point − Point = Vector`, `Point + Vector = Point`, `lerp`, `midpoint`. Pas de `Point + Point`.
3. `Matrix<T, R, C>` (rangée par colonnes, `#[repr(C)]`) : produit, transposée, identité, `determinant` (formules fermées en 2 et 3 dimensions, LU au-delà), `inverse() -> Option`.
4. Décompositions : LU avec pivot partiel, QR (Householder), SVD (Jacobi, d'abord en 2×2 et 3×3), valeurs propres symétriques (Jacobi).
5. `Quaternion` et `UnitQuaternion` : composition, slerp, conversions axe-angle et matrice.
6. `Affine<T, N>` et `Projective<T, N, M>` (ADR-003), `Transform` comme trait de comportement.
7. `UnitVector`/`Normal3` en newtype.

**Tests (proptest)**
- `(A·B)·C ≈ A·(B·C)`, `A · A⁻¹ ≈ I`, `det(AB) ≈ det(A)·det(B)`.
- Une rotation conserve les normes et les distances, `|q| = 1` après composition.
- Comparaison avec `nalgebra` (dépendance de développement). Les conversions vers `nalgebra` et `glam` (features) attendent l'ADR-0011, à accepter avant J5.

**Critères de sortie**
- Propriétés vérifiées sur 10⁵ cas, avec tolérance relative ≤ 1e-12 en f64 pour des matrices bien conditionnées (conditionnement < 10⁶ ; le générateur filtre). Pour l'inverse et le déterminant, dont l'erreur croît forcément avec le conditionnement, elle est divisée par celui-ci (ADR-0003).
- `Vector3<f64>` est `Copy`, de taille 24 octets, sans allocation (test `size_of`).

→ **Passage A → B** : J1 et J2 sont terminés ; l'API des fondations est gelée en `0.0.x`.

---

### J3 : Primitives 2D, WKT de test, visualisation (6 semaines, M3 et M4)

**Tâches**
1. `Segment`, `Line`, `Ray`, `Aabb<T, N>`, `Triangle`, `Rectangle`, `Circle`, `Ellipse`, `Arc`, `Polyline`/`LineString`, `LinearRing`, `Polygon` (anneau extérieur + trous), `MultiPoint`, `MultiLineString`, `MultiPolygon`, `GeometryCollection`, `enum Geometry`.
2. Invariants dans les constructeurs (I19) : `LinearRing::new` exige au moins 4 points et un anneau fermé, sinon il renvoie `Err`. `validate()` complet est prévu en J4.
3. Traits : `Area` (avec un `Output` associé, I18), `SignedArea`, `Perimeter`, `Length`, `Centroid`, `BoundingBox`, `Contains<Point>` (nombre d'enroulement, prédicats exacts ; `locate` distingue intérieur, frontière et extérieur), `ClosestPoint` (point le plus proche et distance).
4. Orientation des anneaux : normalisation (anneau extérieur dans le sens antihoraire, trous dans le sens horaire, convention OGC).
5. Lecteur et écrivain WKT 2D minimal dans `geom-io` (feature `wkt`). C'est d'abord un outil de test.
6. `geom-viz` : export SVG (formes, étiquettes, couleurs) pour chaque exemple.
7. `geom-testkit` : générateurs `proptest` de polygones simples (étoiles, polygones convexes perturbés).

**Critères de sortie**
- Aire, périmètre, centroïde, boîte englobante, point dans polygone et distances point-forme testés, y compris les cas limites : point sur une arête, sur un sommet, polygone dégénéré.
- Le point dans polygone est cohérent avec `orient2d` exact sur les points situés sur la frontière.
- Aller-retour WKT → géométrie → WKT stable sur tout le corpus de test.
- 5 exemples dans `geom/dev/geom-viz/examples/` qui produisent des SVG, exécutés par la CI.

---

### J4 : Algorithmes 2D, première partie (6 semaines, M4 et M5)

**Tâches**
1. Intersection segment-segment exacte dans la décision (prédicats) et en flottant pour le point construit. Classification : aucune intersection, point, chevauchement colinéaire.
2. Enveloppe convexe : chaîne monotone d'Andrew, gestion des points colinéaires (option pour les inclure ou non).
3. Simplification : Douglas-Peucker et Visvalingam-Whyatt (tas). Variante qui préserve la topologie, prévue en J6.
4. Triangulation par oreilles (avec trous, par pontage) qui produit un `IndexedMesh`.
5. Validation OGC (`validate()`) : auto-intersections (paires de segments triées par x, O(n²) au pire), trous à l'intérieur de l'anneau extérieur, anneaux qui se touchent. Rapport : liste de `ValidationError { kind, location }`. Le sens des anneaux n'est pas une erreur, comme dans GEOS ; `Polygon::oriented` le corrige.
6. Mesures : distances de Hausdorff (discrète) et de Fréchet (discrète).
7. Découpage par rectangle : `clip_by_rect` (Liang-Barsky pour les lignes ; Sutherland-Hodgman pour les polygones, mais en reliant les points d'entrée et de sortie dans l'ordre le long de chaque côté : un polygone coupé en plusieurs parties donne un `MultiPolygon` valide, sans arêtes dégénérées à nettoyer). Le générateur de tuiles de l'application de cartes en dépend (voir PLAN-GLOBAL.md).

**Critères de sortie**
- Enveloppe : propriété « tous les points sont à l'intérieur ou sur la frontière, et l'enveloppe est convexe » vérifiée sur 10⁵ nuages, y compris des nuages colinéaires et en double.
- Triangulation par oreilles : somme des aires des triangles égale à l'aire du polygone (tolérance), sur 10⁴ polygones générés avec trous.
- `validate()` concorde avec `IsValid` de GEOS sur le corpus de validité JTS. Taux cible ≥ 95 %, écarts documentés.

**Résultat** : 916 cas sur 916 concordent (785 valides, 131 invalides). Un 917ᵉ cas, `POINT EMPTY`, n'est pas représentable par `Point`.

---

### J5 : Index spatiaux 2D et formats SIG (4 semaines, M5 et M6)

Ce jalon a été avancé : il était en phases 8 et 9 dans la feuille de route (I1).

**Tâches**
1. Trait `SpatialIndex<T, N>` : `bulk_load`, `query_aabb`, `nearest`, `nearest_k`, `within_radius`. `insert`, `remove` et `nearest_by` (distance exacte à une forme) n'existent que sur le R-tree, car le k-d tree est statique.
2. R-tree : chargement en masse STR, insertion et suppression (R*-tree pour la répartition). Requêtes par itérateurs sans allocation.
3. k-d tree statique (construction par médiane).
4. Courbes Z-order et Hilbert (tri et partitionnement).
5. Formats dans `geom-io` : WKB (lecture et écriture, petit et grand boutisme, EWKB avec SRID), GeoJSON (feature `geojson`), `Feature` avec ses attributs (I12), `GeoCoord` avec Z et M (ADR-005).
6. Cibles de fuzzing : `fuzz_wkt`, `fuzz_wkb`, `fuzz_geojson`.

**Critères de sortie**
- Le résultat de chaque requête est identique à celui d'une recherche linéaire sur 10⁴ requêtes aléatoires (oracle).
- Benchmark de 10⁴ à 10⁷ points : la latence médiane de `query_aabb` (petite fenêtre) et de `nearest` croît au plus de ×2 entre 10⁵ et 10⁷, ce qui est cohérent avec une croissance logarithmique. Performance ≤ 2 × `rstar` sur le même jeu.
- 1 heure de fuzzing par format sans panique.

**Résultat** (Apple M3 Pro, points uniformes, temps médians)

| Requête | 10⁵ points | 10⁷ points | Croissance | `rstar`, 10⁷ points |
|---|---|---|---|---|
| `query_aabb`, R-tree (10 résultats) | 0,47 µs | 0,98 µs | ×2,1 | 1,40 µs |
| `nearest`, R-tree | 0,34 µs | 0,93 µs | ×2,8 | 1,07 µs |
| `nearest`, k-d tree | 0,18 µs | 0,54 µs | ×3,0 | 1,07 µs |

- Performance : au pire 1,15 fois le temps de `rstar` (`query_aabb` sur 10⁵ points), et moins que lui sur 10⁷ points, au chargement et à l'insertion. **Critère atteint.**
- Croissance : **le seuil de ×2 n'est pas atteint** (`rstar` : ×2,4 à ×3,4). Avec des requêtes groupées dans une zone de 10 000 points, le temps est le même sur 10⁵ et 10⁷ points. Le cache du processeur est donc une explication probable, mais non démontrée : ces requêtes visitent aussi moins de nœuds différents.
- Oracle : 10⁴ cas aléatoires par dimension (1, 2, 3 et 5) dans la CI, identiques à la recherche linéaire.
- Fuzzing : 1 heure par format sans panique (WKT : 209 millions d'essais, WKB : 258 millions, GeoJSON : 272 millions). **Critère atteint.**

---

### J6 : Algorithmes 2D, seconde partie : overlay, booléens, DE-9IM, Delaunay (12 semaines, M6 à M9)

C'est le jalon le plus risqué. Il est découpé en sous-jalons, chacun avec une limite de temps.

| Sous-jalon | Durée | Contenu |
|---|---|---|
| J6a | 2 sem. | Intersections multiples : Bentley-Ottmann, ou balayage + R-tree pour la version pratique. Version exacte de référence sur rationnels pour les tests. |
| J6b | 2 sem. | `geom-topo` minimal : graphe planaire 2D (nœuds, arêtes orientées, étiquetage gauche/droite). `PrecisionModel` (flottant ou grille fixe) et arrondi sur grille. |
| J6c | 3 sem. | Booléens Martinez-Rueda-Feito : union, intersection, différence, différence symétrique, sur polygones et multipolygones avec trous. |
| J6d | 2 sem. | Matrice DE-9IM (`relate`) et prédicats nommés (`intersects`, `contains`, `within`, `touches`, `crosses`, `overlaps`, `covers`, `equals_topo`). |
| J6e | 2 sem. | Delaunay : Bowyer-Watson (avec `incircle` exact), puis Delaunay contraint (insertion de contraintes, retournement d'arêtes). Voronoï par dualité. |
| J6f | 1 sem. | Buffer : décalage de segments, jointures (rondes, en onglet, biseautées), puis union avec les booléens. Simplification qui préserve la topologie. |

**Avancement**
- J6a : `segment_intersections` (R-tree, et non Bentley-Ottmann) et `split_at_intersections`. Comparés à une référence exacte sur fractions et à l'examen de toutes les paires. 100 000 segments courts sont découpés en 0,2 s (Apple M3 Pro).
- J6b : `PlanarGraph`, vérifié par la formule d'Euler. `PrecisionModel` avec arrondi sur grille (Hobby), répété jusqu'à ce qu'aucun point ne soit à moins d'un demi-pas d'un segment.
- J6c : `BooleanOps` et `union_all`. Le découpage aux intersections précède le balayage de Martínez-Rueda-Feito, au lieu d'en faire partie : l'ordre des arêtes est alors exact du début à la fin, et les anneaux sont reconstruits avec `PlanarGraph`.
  - JTS, résultats attendus : 312 cas sur 316 concordent. Les 4 autres diffèrent par des lamelles très fines ; leur aire est juste à l'arrondi près, d'après un calcul exact séparé.
  - JTS, cas de robustesse issus de GEOS, PostGIS et QGIS : 2 036 sur 2 036 donnent des résultats valides, aux aires cohérentes.
  - Ensembles de cases d'un damier : aire et nombre de polygones exacts. Paires aléatoires : validité, aires et appartenance de points.
  - Reste à faire : points et lignes dans les opérations, et fuzzing de 24 heures.
- J6d : `Relate` et `IntersectionMatrix`. Aucun point n'est construit : l'ordre des arêtes autour de chaque rencontre suffit, donc le résultat est exact.
  - JTS : 5 709 cas sur 5 711 concordent. Les deux autres sont des choix expliqués dans le test : un point à 4·10⁻¹⁷ du bord, et une ligne de longueur nulle.
  - JTS, cas non comparés : 220 collections dont les polygones se chevauchent ou partagent un côté (JTS en prend l'union), 24 collections qui mêlent lignes et polygones (refusées par une erreur), 56 géométries que nos types ne représentent pas.
  - Ensembles de cases, côtés et points d'un damier : matrices exactes.
- J6e : `Delaunay` (Bowyer-Watson, avec arêtes imposées), `triangulate_delaunay` et `voronoi_cells`. Toutes les décisions sont exactes ; seuls les coins des cellules de Voronoï sont arrondis.
  - Cercles vides selon `incircle` exact sur 10⁵ jeux de points, alignés et cocycliques compris. **Critère atteint.**
  - Vitesse, pour 10⁶ points aléatoires : 0,32 s, comme `delaunator`, et 0,35 s pour `spade` (Apple M3 Pro). Un polygone de 10⁶ sommets prend 0,52 s.
  - Point faible : 3,6 s pour une grille régulière de 10⁶ points. Ils sont cocycliques quatre par quatre, ce qui impose le calcul exact de `incircle`. À accélérer avant les MNT de S4.
- J6f : `Buffer` (jointures rondes, en onglet, biseautées ; bouts ronds, plats, carrés ; distances négatives) et `SimplifyTopology`.
  - JTS, zones tampons : 157 cas sur 157 concordent : l'aire de la différence est inférieure à 0,5 % de la distance, multipliée par la longueur des deux contours. Formes et points aléatoires : le contour est à la distance demandée, à l'écart documenté des arcs près.
  - Vitesse, pour le littoral mondial de Natural Earth (411 000 points, Apple M3 Pro) : 9 s à 0,01°, 25 s à 0,1° (le pire cas), 4 s à 1°, 0,6 s à 10°. Avec des jointures en onglet ou biseautées, une distance bien plus grande que les détails reste lente.
  - Simplification : une frontière commune reste commune. Les pays de Natural Earth (548 000 points) passent à 135 000 points en 1,3 s, sans trou ni chevauchement nouveau. Sur des cartes aléatoires, `relate` donne les mêmes matrices avant et après.
- En mode flottant, si les arrondis créent sans cesse de nouveaux croisements (droites presque confondues), une grille très fine prend le relais : 2⁴⁶ pas au moins pour la plus grande coordonnée. Même principe que la dernière étape de JTS OverlayNGRobust.

Reporté hors du périmètre garanti : squelette droit, Delaunay par division récursive.

**Outils**
- Lanceur des tests XML JTS dans `geom-testkit` : il lit les cas, exécute l'opération et compare après normalisation (I9).
- Comparaison normalisée : `normalize()` (ordre canonique des anneaux et des sommets), puis `relate(attendu, obtenu)` qui doit donner « égal » ou une différence symétrique d'aire inférieure à ε·aire.

**Critères de sortie**
- ≥ 95 % des cas JTS d'overlay et de relate sont réussis ; chaque échec est catégorisé et rattaché à un ticket.
- Propriété `aire(A∪B) + aire(A∩B) ≈ aire(A) + aire(B)` vérifiée sur 10⁴ paires aléatoires.
- Delaunay : propriété du cercle vide vérifiée par `incircle` exact sur 10⁴ jeux, y compris des points cocycliques et alignés.
- 24 heures de fuzzing cumulées sur les booléens sans panique ni boucle infinie (délai par cas).

**Plan B** : si J6c dépasse 5 semaines, utiliser `i_overlay` temporairement derrière un trait `BooleanOps`, le temps de terminer l'implémentation maison. L'API ne change pas.

---

### J7 : Géodésie, systèmes de coordonnées, release 0.1 (6 semaines, M9 à M11)

**Tâches**
1. Ellipsoïdes (WGS 84, GRS 80, Clarke 1880 IGN/RGS, Clarke 1866…) et datums.
2. Transformations de datum : Helmert à 7 paramètres, Molodensky abrégé. Jeux de paramètres pour les datums africains courants (Arc 1950, Adindan, Minna, Cap, Carthage, Point 58…), d'après les valeurs EPSG.
3. Projections directes et inverses : Mercator, Web Mercator, transverse de Mercator / UTM (zones 26 à 40, I14), Lambert conique conforme (1SP et 2SP), équirectangulaire.
4. Géodésie : haversine, Vincenty (gestion de la non-convergence aux antipodes), Karney (problème direct et inverse, port de GeographicLib).
5. `Crs` décrit par code EPSG pour un sous-ensemble embarqué (Afrique + mondial), sans dépendance à PROJ.
6. Façade `geom` 0.1 : `prelude`, documentation, guide d'architecture, publication sur crates.io.

**Critères de sortie**
- Projections : aller-retour à moins de 1 mm, écart avec PROJ (sorties pré-calculées) inférieur à 1 mm sur une grille couvrant l'Afrique.
- Karney : écart avec les données de test officielles de GeographicLib inférieur à 15 nm.
- `cargo semver-checks` mis en place et passant. `geom 0.1.0` publié.

**Avancement**
- J7a : `Ellipsoid` et `Geodesic` (distance, azimuts, point d'arrivée, longueur, aire), portés de GeographicLib pour les ellipsoïdes proches de la Terre ; `haversine` et `vincenty`.
  - Données officielles, 500 000 cas : écart maximal de 7,5 nm pour le problème inverse et de 12,5 nm pour le problème direct. **Critère atteint.**
  - Vitesse : 0,5 µs pour l'inverse et 0,2 µs pour le direct, comme la bibliothèque C (Apple M3 Pro).
  - Vincenty reste à moins de 0,1 mm, mais ne converge pas pour des points presque opposés : une erreur le signale.
- J7b à J7d : `Datum`, `Helmert` (7 paramètres) et `molodensky` ; `Projection` (Mercator, Web Mercator, transverse de Mercator et UTM, Lambert conique conforme, équirectangulaire) ; `Crs` par code EPSG, avec conversion de géométries entières.
  - 92 systèmes géographiques, 221 cartes nationales et 151 transformations de datum, extraits du registre EPSG par `scripts/generate-epsg.py`, plus les systèmes mondiaux (4326, 3857, 3395, 4087, UTM).
  - Écart avec PROJ 9.3 : 0,14 mm au plus sur 1 028 points d'Afrique et des zones UTM, et 0,10 mm sur 453 changements de datum. Aller-retour : moins de 1 µm. **Critère atteint.**
  - Transverse de Mercator, données de référence de Karney : 4 nm jusqu'à 40° du méridien central, 6 µm à 60° (limite acceptée).
  - Non pris en charge : projection oblique de Laborde (Madagascar), méridien de Paris, grilles de décalage (NTv2). Les codes 29738 et 29739 (UTM 38S et 39S) couvrent Madagascar.
- J7e : guide d'architecture (`geom/ARCHITECTURE.md`), README et documentation de la façade. La CI construit les paquets comme pour crates.io, et `cargo semver-checks` compare l'API à la dernière version dès qu'une étiquette `geom-v*` existe.
  - Reste à faire : choisir le nom publié (`geom` est déjà pris sur crates.io), passer en 0.1.0, publier.

→ **Passage B → C** : release 0.1 publiée et utilisable pour prototyper la carte et le SIG.

---

### J8 : Primitives 3D, BVH (6 semaines, M11 et M12)

**Tâches**
1. `Plane`, `Ray3`, `Segment3`, `Triangle3`, `Obb`, `Sphere`, `Capsule`, `Cylinder`, `Cone`, `Torus`, `Tetrahedron`, prismes, pyramides, solides de Platon. Maillage triangulaire `IndexedMesh` enrichi (normales, UV optionnelles).
2. Prédicat `insphere` exact (I16).
3. Intersections : rayon-forme (Möller-Trumbore pour les triangles), SAT, GJK + EPA (formes convexes).
4. Volumes, aires de surface, distance point-forme, point le plus proche.
5. BVH (heuristique d'aire de surface), octree.
6. Formats OBJ et STL (lecture et écriture), glTF en écriture, via `geom-viz`.
7. `Frustum` (volume de vue, 6 plans) : tests contre une boîte englobante et une sphère, pour éliminer ce qui est hors champ. `Heightfield` (grille d'altitudes) : intersection rayon-champ de hauteurs (parcours DDA), interpolation bilinéaire de l'altitude. Ces deux types sont nécessaires à la 3D géospatiale (PLAN-GLOBAL.md, §8).

**Critères de sortie**
- Intersections rayon-forme validées contre une méthode de référence (échantillonnage dense ou calcul analytique) sur 10⁵ rayons.
- GJK : concordance avec SAT sur 10⁵ paires de boîtes orientées et de polyèdres convexes.
- BVH : ≥ 10 M rayons par seconde sur la machine de référence, avec une scène de 1 M de triangles (lancer de rayons, sans `rayon`).

---

### J9 : Topologie et maillages (8 semaines, M13 et M14)

**Tâches**
1. DCEL / demi-arêtes : construction depuis `IndexedMesh`, itérateurs (anneau d'un sommet, faces voisines), opérations élémentaires (retournement, effondrement et découpe d'arête).
2. Validité : variété, orientation cohérente, bord, caractéristique d'Euler, réparation simple (soudure de sommets).
3. Normales (par face, par sommet pondérées par angle), subdivision de Loop et de Catmull-Clark.
4. Décimation par erreur quadrique (Garland-Heckbert).
5. CSG sur maillages, en version de démonstration seulement (non robuste, documentée comme telle). La CSG robuste est reportée (§5).

**Critères de sortie**
- Un maillage OBJ valide reste valide (variété, orientation, Euler cohérent) après chaque opération, sur un corpus de 20 modèles (Thingi10K, domaine public ou CC0 ; 8 sont déjà dans `data/manifests/thingi10k.toml`).
- Décimation : erreur de Hausdorff mesurée et rapportée ; pas de face retournée.

---

### J10 : Courbes et surfaces (6 semaines, M15 et M16)

**Tâches**
1. Bézier (de Casteljau, dérivées, subdivision, élévation de degré).
2. B-splines (de Boor, insertion de nœuds), NURBS (courbes et surfaces), Catmull-Rom.
3. Surfaces de révolution, d'extrusion et de balayage simple.
4. Tessellation adaptative (critère de flèche) qui produit un `IndexedMesh`.
5. Courbure, longueur d'arc (Gauss-Legendre).

**Critères de sortie**
- Les cercles et coniques en NURBS rationnelles sont exacts : distance au centre égale au rayon à 1e-12 près.
- Tessellation : la flèche maximale mesurée reste inférieure à la tolérance demandée.
- Comparaison avec les exemples de *The NURBS Book* (valeurs tabulées).

→ **Passage C → D** : pipeline OBJ → décimation → subdivision → glTF démontré dans `examples/`.

---

### J11 : Dimension N (6 semaines, M17 et M18)

**Tâches**
1. `PointD<T>`/`VectorD<T>` à dimension dynamique (I15), conversions avec la variante statique.
2. Prédicats nD exacts : signe d'un déterminant (expansions, ou rationnels en repli).
3. Simplexes, hyperplans, hypercubes, hypersphères, volume nD.
4. Quickhull nD, Delaunay nD (par relèvement sur le paraboloïde, puis enveloppe convexe en N+1 dimensions).
5. Projections et sections nD vers 3D (visualisation 4D exportée en glTF).
6. k-d tree nD.

**Critères de sortie**
- Quickhull nD concorde avec Qhull (sorties pré-calculées) pour N de 2 à 6.
- Delaunay nD : propriété de la sphère vide vérifiée exactement pour N de 2 à 4.

---

### J12 : Performance et portabilité (4 semaines dédiées, M19 et M20, plus un suivi continu)

**Tâches**
1. Profilage (`flamegraph`, `perf`, compteur d'allocations `dhat`) sur les 10 benchmarks clés.
2. SIMD avec `wide` (feature `simd`) sur les traitements par lots de points (transformations, calcul de boîtes englobantes, `orient2d` sur des lots).
3. `rayon` (feature) : chargement en masse du R-tree, triangulation par lots, reprojection.
4. Disposition « struct of arrays » : `PointCloud<T, N>`.
5. Wasm (`wasm-bindgen`, démonstration navigateur avec un export SVG), FFI C (`cbindgen`) sur un sous-ensemble (WKT → opération → WKT), `uniffi` pour mobile en prototype.
6. `unsafe` : chaque bloc commenté (`// SAFETY:`), vérifié avec `miri` en CI.

**Critères de sortie**
- Suivi de régression des benchmarks en CI (seuil de +10 %).
- `cargo build --no-default-features --features libm` passe pour `thumbv7em-none-eabihf` (cible embarquée).
- Démonstration Wasm et en-tête C publiés.

---

## 5. Périmètre : garanti, optionnel, reporté

| Catégorie | Éléments |
|---|---|
| **Garanti en 20 mois** | Jalons J0 à J12 tels que décrits ci-dessus |
| **Optionnel, si avance** | Squelette droit, Delaunay par division récursive, Vatti, quadtree générique, FlatGeobuf, GeoParquet, MVT/PMTiles (prévu en tout début de développement de l'application de cartes) |
| **Reporté (après la v1)** | CSG robuste, B-Rep complet, historique paramétrique, découpe NURBS, STEP/IGES, H3, Contraction Hierarchies, raster et algèbre de cartes, géocodage, iOS natif |

Les éléments propres aux applications (raster, réseau routier, rendu `wgpu`, interface) restent hors du noyau, comme l'indique la feuille de route.

---

## 6. Stratégie transverse

### 6.1 Définition de « terminé » (pour chaque fonction publique)

- [ ] Documentation : résumé, complexité, erreurs, exemple exécutable (doctest), formule en KaTeX si utile.
- [ ] Tests unitaires : cas nominal, cas limites, dégénérescences (points confondus, colinéaires, aire nulle, NaN).
- [ ] Au moins une propriété `proptest` si un invariant existe.
- [ ] Benchmark si la fonction est sur un chemin critique.
- [ ] Aucun `panic!` atteignable depuis l'API ; `clippy` sans avertissement.
- [ ] Entrée dans `CHANGELOG.md`.

### 6.2 Robustesse numérique (règles)

1. Toute décision passe par un prédicat exact de `geom-num`. Interdiction de recalculer un déterminant « à la main » dans `geom-algo` (lint `clippy::disallowed_methods` ou revue).
2. Les constructions prennent un `Tolerance` ou un `PrecisionModel` explicite.
3. Les NaN et infinis sont rejetés à la construction des géométries (`Err(GeomError::NonFinite)`).
4. Chaque algorithme a une version de référence lente et exacte (rationnels), utilisée comme oracle dans les tests.

### 6.3 Pyramide de tests

| Niveau | Outil | Quand |
|---|---|---|
| Unitaire | `cargo test` | À chaque commit |
| Propriétés | `proptest` (256 cas en CI, 10⁵ chaque nuit) | Commit et nuit |
| Référence | `geom-testkit` (JTS XML, GeographicLib, PROJ, Qhull) | Chaque nuit |
| Différentiel | `robust`, `geo`, `rstar` en dépendances de développement | Chaque nuit |
| Fuzzing | `cargo-fuzz` (formats, booléens) | Chaque nuit, 1 h par cible |
| Snapshots | `insta` (triangulations, maillages) | Commit |
| Visuel | `geom-viz`, revue manuelle des SVG et glTF | À chaque jalon |

### 6.4 Méthode d'apprentissage (intégrée aux jalons)

Pour chaque algorithme :

1. Lire le chapitre théorique.
2. Implémenter sans regarder de code existant.
3. Tester et visualiser.
4. Comparer avec `geo`, CGAL ou GEOS.
5. Consigner les écarts dans un ADR ou dans `docs/learning/`.

---

## 7. Registre des risques

| Risque | Probabilité | Impact | Atténuation |
|---|---|---|---|
| Booléens 2D non robustes ou en retard | Élevée | Élevé | Limite de temps J6c, arrondi sur grille, plan B `i_overlay` derrière un trait |
| Dérive du périmètre | Élevée | Élevé | Tableau du §5, tout ajout passe par un ADR |
| Généricité trop lourde (temps de compilation, erreurs) | Moyenne | Moyen | ADR-012, alias de traits, mesure de `cargo build --timings` |
| `generic_const_exprs` tentant | Moyenne | Moyen | ADR-001 et 003 : stable uniquement |
| Démotivation sur un projet long | Moyenne | Élevé | Publication régulière (0.1 au 10e mois), démonstrations visuelles à chaque jalon |
| Licence des jeux de référence | Faible | Moyen | ADR-010 |
| Précision f32 insuffisante pour le SIG | Moyenne | Moyen | f64 par défaut en SIG ; f32 pour le rendu seulement ; entiers pour les tuiles |

---

## 8. Démarrage : les deux premières semaines

1. `cargo new --lib` pour chaque crate du §3.1 dans un workspace ; `rust-toolchain.toml` ; `[workspace.lints]`.
2. Pipeline CI (§J0), dont la vérification `no_std` et Wasm.
3. Rédiger les ADR 001 à 012 (une demi-page chacun).
4. `geom-num` : traits `Scalar`/`Real`/`Float` et premiers tests ; prototype `two_sum`/`two_product`.
5. Premier exemple `examples/hello_svg.rs` (un triangle exporté en SVG) pour valider la chaîne de visualisation.
