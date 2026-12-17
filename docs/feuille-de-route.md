# Bibliothèque de géométrie en Rust — feuille de route complète

Dec 8, 2026 · @Bossia Daha Jean-christophe

## Vision et objectifs

L'objectif est un noyau géométrique unique, générique en dimension et en précision, sur lequel reposeront trois produits : un SIG pour l'Afrique, un modeleur 3D à nD et une application de cartes. Construire ce noyau soi-même est d'abord un projet d'apprentissage : chaque couche correspond à un savoir réutilisé plus tard.

| Futur produit | Ce que la lib doit fournir | Savoir acquis |
| --- | --- | --- |
| SIG Afrique | Géométries OGC (Point, LineString, Polygon, Multi\*), prédicats DE-9IM, opérations booléennes, projections, index spatiaux | Topologie, géodésie, formats (WKT, WKB, GeoJSON, GeoPackage) |
| Modeleur 3D à nD | Vecteurs et transformations en dimension N, maillages, B-Rep, courbes et surfaces NURBS, CSG | Algèbre linéaire, géométrie projective, topologie des maillages |
| Application de cartes | Tuiles vectorielles, simplification, triangulation pour le GPU, requêtes spatiales rapides | Performance, SIMD, parallélisme, rendu |

Trois principes guident tout le projet :

- **Correction d'abord** : prédicats robustes et tests par propriétés avant toute optimisation.
- **Abstraction à coût nul** : génériques et traits Rust, aucune allocation dans les types de base.
- **Interopérabilité** : rester compatible avec l'écosystème (`geo-types`, `nalgebra`, `glam`) par des conversions, sans en dépendre dans le cœur.

## Prérequis à maîtriser

Deux socles s'apprennent en parallèle : les mathématiques qui définissent les objets, et le Rust qui permet de les exprimer sans coût à l'exécution.

### Mathématiques

1. **Algèbre linéaire** : vecteurs, produit scalaire et vectoriel, matrices, déterminant (base de tous les prédicats d'orientation), inversion, décompositions (LU, QR, SVD), valeurs propres.
2. **Géométrie analytique** : équations paramétriques et implicites des droites, plans, coniques et quadriques ; distances ; intersections.
3. **Transformations** : translations, rotations (matrices, angles d'Euler, quaternions, rotors), échelles, cisaillements, coordonnées homogènes et matrices 4×4.
4. **Géométrie projective et algèbre géométrique** : points à l'infini, dualité point/droite ; l'algèbre de Clifford généralise proprement les rotations à n dimensions.
5. **Géométrie algorithmique** : enveloppe convexe, triangulation de Delaunay, diagramme de Voronoï, balayage (sweep line), arrangements.
6. **Topologie** : relations spatiales (modèle DE-9IM), demi-arêtes, caractéristique d'Euler, variétés.
7. **Courbes et surfaces** : Bézier, B-splines, NURBS, continuité C⁰/C¹/C², subdivision.
8. **Analyse numérique** : virgule flottante IEEE 754, epsilon machine, erreurs d'arrondi, arithmétique exacte ou adaptative.
9. **Géodésie** (pour le SIG) : ellipsoïdes (WGS 84), datums, projections (UTM, Mercator, Lambert), distances sur la sphère (haversine, Vincenty, Karney).

### Rust

- **Traits et génériques** : traits associés, bornes (`where T: Float`), traits de `num-traits`, implémentations de `Add`, `Sub`, `Mul`, `Neg`, `Index`.
- **Const generics** : `Point<T, const N: usize>` pour une même définition en 2D, 3D et nD.
- **Propriété et emprunts** : itérateurs sans copie, `Cow`, durées de vie dans les vues sur les géométries.
- **Gestion d'erreurs** : `Result`, types d'erreur précis avec `thiserror`, pas de `panic!` dans l'API publique.
- **Organisation** : workspace Cargo, features optionnelles (`serde`, `std`/`no_std`, `simd`, `rayon`), visibilité `pub(crate)`.
- **Qualité** : `clippy`, `rustfmt`, tests unitaires, `proptest`, benchmarks `criterion`, `cargo doc` avec doctests.
- **Performance** : disposition mémoire (`#[repr(C)]`, struct of arrays), SIMD (`std::simd`, `wide`), parallélisme `rayon`, `unsafe` maîtrisé et documenté.
- **Multiplateforme** : compilation vers WebAssembly (`wasm-bindgen`), Android et iOS, FFI C pour d'autres langages.

## Architecture propre

La bibliothèque est un workspace Cargo découpé en couches : chaque crate ne dépend que des couches inférieures, et le cœur ne dépend d'aucun format, d'aucun moteur de rendu ni d'aucune bibliothèque externe lourde.

### Crates du workspace

| Crate | Couche | Rôle | Dépend de |
| --- | --- | --- | --- |
| `geom-num` | Fondations | Trait `Scalar`/`Float`, epsilon, comparaisons tolérantes, prédicats robustes (orientation, incircle) | `num-traits` uniquement |
| `geom-linalg` | Fondations | `Vector<T, N>`, `Matrix<T, R, C>`, quaternions, transformations affines et projectives | `geom-num` |
| `geom-core` | Domaine | Primitives et formes : points, segments, droites, polygones, cercles, plans, polyèdres, boîtes englobantes | `geom-num`, `geom-linalg` |
| `geom-topo` | Domaine | Structures topologiques : demi-arêtes (DCEL), maillages, B-Rep, graphes planaires | `geom-core` |
| `geom-algo` | Algorithmes | Mesures, distances, intersections, booléens, enveloppe convexe, triangulation, simplification, Voronoï | `geom-core`, `geom-topo` |
| `geom-index` | Algorithmes | R-tree, quadtree, octree, k-d tree, BVH, grilles | `geom-core` |
| `geom-curves` | Algorithmes | Bézier, B-splines, NURBS, surfaces paramétriques, tessellation | `geom-linalg`, `geom-core` |
| `geom-geo` | Adaptateurs | Systèmes de coordonnées, projections, calculs géodésiques | `geom-core` |
| `geom-io` | Adaptateurs | WKT, WKB, GeoJSON, OBJ, STL, glTF, conversions vers `geo-types` et `nalgebra` | Toutes, derrière des features |
| `geom` | Façade | Réexporte une API publique stable et un `prelude` | Toutes |

### Principes de conception

- **Dépendances vers l'intérieur** (clean architecture) : les formats de fichiers et les bibliothèques tierces sont des adaptateurs en périphérie ; le domaine ne les connaît pas.
- **Comportements par traits, données par structs** : `Area`, `Perimeter`, `Length`, `Centroid`, `BoundingBox`, `Contains<Rhs>`, `Intersects<Rhs>`, `Distance<Rhs>`, `Transform<T>`. Chaque forme implémente les traits qui ont un sens pour elle.
- **Invariants dans les constructeurs** : `Polygon::new` renvoie `Result<Polygon, GeomError>` et garantit un anneau fermé ; `Normal3` garantit un vecteur unitaire (pattern newtype).
- **Types différents pour des sens différents** : `Point` (position) et `Vector` (déplacement) ne s'additionnent pas de la même façon ; `Point + Vector = Point`, `Point - Point = Vector`.
- **Petites fonctions pures** : pas d'état global, pas de mutation cachée ; les algorithmes prennent des références et renvoient de nouvelles valeurs.
- **SOLID adapté à Rust** : un trait = une responsabilité ; extension par nouvelles implémentations (ouvert/fermé) ; enum `Geometry` pour le polymorphisme fermé, `dyn Trait` seulement aux frontières.
- **Nommage explicite** : `signed_area`, `is_convex`, `closest_point_to` ; pas d'abréviations obscures.
- **API stable et versionnée** : SemVer, `#[non_exhaustive]` sur les enums publics, `CHANGELOG.md`.

### Squelette d'un type

```rust
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point<T: Scalar, const N: usize> {
    coords: [T; N],
}

pub type Point2<T> = Point<T, 2>;
pub type Point3<T> = Point<T, 3>;

impl<T: Scalar, const N: usize> Sub for Point<T, N> {
    type Output = Vector<T, N>;
    fn sub(self, rhs: Self) -> Vector<T, N> { /* ... */ }
}

pub trait Area<T> {
    fn area(&self) -> T;
}
```

## Phases de construction pas à pas

Chaque phase se termine par du code testé, documenté et mesuré : on ne passe à la suivante que lorsque ses critères de sortie sont atteints.

1. **Phase 0 — Outillage.** Workspace Cargo, CI (GitHub Actions ou Forgejo) avec `fmt`, `clippy -D warnings`, tests, couverture (`cargo-llvm-cov`), `cargo deny`, publication de la doc.
   - Sortie : un commit vide passe la CI en moins de 5 minutes.
2. **Phase 1 — Scalaires et tolérances.** Trait `Scalar` (f32, f64, puis rationnels exacts), `approx_eq`, epsilon relatif et absolu, `orient2d`/`orient3d` et `incircle` robustes (méthode de Shewchuk).
   - Sortie : les prédicats donnent le bon signe sur des points presque alignés.
3. **Phase 2 — Algèbre linéaire.** `Vector<T, N>`, `Matrix<T, R, C>`, opérateurs, produit scalaire, produit vectoriel (3D), norme, normalisation, déterminant, inverse, quaternions, `Transform` affine et projective.
   - Sortie : propriétés vérifiées par `proptest` (associativité, inverse × matrice = identité à epsilon près).
4. **Phase 3 — Primitives 2D.** Point, Vector, Segment, Line, Ray, AABB, puis Triangle, Rectangle, Circle, Ellipse, Polyline, Polygon (anneau extérieur + trous), Multi\*.
   - Sortie : aire, périmètre, centroïde, boîte englobante, point dans polygone, distances point-forme.
5. **Phase 4 — Algorithmes 2D.** Intersections segment-segment, enveloppe convexe, simplification (Douglas-Peucker, Visvalingam), triangulation (ear clipping, puis Delaunay contraint), opérations booléennes (Martinez-Rueda ou Vatti), buffer/offset, prédicats DE-9IM.
   - Sortie : résultats identiques à GEOS/JTS sur un jeu de cas de référence.
6. **Phase 5 — Primitives 3D.** Point3, Plane, Ray3, Segment3, Triangle3, AABB, OBB, Sphere, Capsule, Cylinder, Cone, Torus, polyèdres réguliers, maillages triangulaires.
   - Sortie : volume, aire de surface, intersections rayon-forme, distance point-forme.
7. **Phase 6 — Topologie et maillages.** DCEL / demi-arêtes, vérification de variété, normales, subdivision (Loop, Catmull-Clark), décimation (quadric error), CSG, B-Rep simple.
   - Sortie : un maillage chargé depuis OBJ reste valide après chaque opération.
8. **Phase 7 — Courbes et surfaces.** Bézier (de Casteljau), B-splines (de Boor), NURBS, surfaces de révolution et d'extrusion, tessellation adaptative.
9. **Phase 8 — Index spatiaux.** R-tree (chargement STR), quadtree, octree, k-d tree, BVH ; requêtes par fenêtre, plus proches voisins, rayon.
   - Sortie : requêtes en O(log n) mesurées sur 10 millions de points.
10. **Phase 9 — Géodésie et SIG.** CRS, projections, distances géodésiques, formats WKT/WKB/GeoJSON, tuiles vectorielles (MVT).
11. **Phase 10 — Dimension N.** Généralisation : simplexes, enveloppe convexe nD (Quickhull), triangulation de Delaunay nD, polytopes, projections nD vers 3D.
12. **Phase 11 — Performance et portabilité.** SIMD, `rayon`, `no_std`, WebAssembly, FFI C ; profils avec `perf` et `flamegraph`.

## Catalogue des formes et objets

Une bibliothèque « complète » couvre six familles ; les objets marqués P1 sont indispensables au SIG et aux cartes, P2 au modeleur 3D, P3 à la dimension N.

| Famille | Objets | Opérations clés | Priorité |
| --- | --- | --- | --- |
| Primitives 0D–1D | Point, Vector, Segment, Line (infinie), Ray, Polyline / LineString, Arc de cercle | Longueur, direction, distance, projection orthogonale, intersection | P1 |
| Surfaces 2D | Triangle, Rectangle, Carré, Polygone (simple, convexe, avec trous), Polygone régulier, Cercle, Ellipse, Secteur, Anneau | Aire, périmètre, centroïde, convexité, contenance, booléens | P1 |
| Collections et SIG | MultiPoint, MultiLineString, MultiPolygon, GeometryCollection, Feature (géométrie + attributs) | Prédicats DE-9IM, union, dissolution, buffer, validation OGC | P1 |
| Volumes 3D | Plan, Sphère, Ellipsoïde, Boîte (AABB, OBB), Cube, Cylindre, Cône, Capsule, Tore, Tétraèdre, Prisme, Pyramide, solides de Platon | Volume, aire de surface, intersection rayon, distance, inclusion | P2 |
| Maillages et B-Rep | Maillage triangulaire, maillage polygonal, demi-arêtes, maillage tétraédrique, B-Rep (faces, arêtes, sommets) | Normales, validité, subdivision, décimation, CSG | P2 |
| Courbes et surfaces libres | Bézier, B-spline, NURBS (courbes et surfaces), Catmull-Rom, surfaces de révolution, extrusions, lofts | Évaluation, dérivées, courbure, subdivision, tessellation | P2 |
| Dimension N | Point et vecteur nD, hyperplan, simplexe, hypercube, hypersphère, polytope convexe | Enveloppe convexe, Delaunay, projection vers 3D, volume nD | P3 |

Quatre types transverses accompagnent toutes les familles : `Aabb<T, N>` (boîte englobante), `Transform<T, N>`, `Tolerance<T>` et l'enum `Geometry` qui unifie les formes pour les collections hétérogènes.

## Algorithmes fondamentaux et index spatiaux

Une vingtaine d'algorithmes couvrent l'essentiel des besoins des trois produits ; les implémenter soi-même est le cœur de l'apprentissage.

| Domaine | Algorithmes à implémenter | Complexité visée | Usage |
| --- | --- | --- | --- |
| Prédicats | Orientation, incircle / insphere (Shewchuk adaptatif) | O(1) | Tout le reste en dépend |
| Inclusion | Point dans polygone (winding number), point dans polyèdre | O(n) | Sélection, clic sur carte |
| Intersections | Segment-segment, Bentley-Ottmann (balayage), rayon-triangle (Möller-Trumbore), SAT, GJK + EPA | O((n+k) log n) | Topologie, collisions, picking 3D |
| Enveloppes | Graham / Andrew (2D), Quickhull (3D et nD) | O(n log n) | Analyse, simplification |
| Triangulation | Ear clipping, Delaunay (Bowyer-Watson, puis divide and conquer), Delaunay contraint, Voronoï par dualité | O(n log n) | Rendu GPU, MNT, zones d'influence |
| Booléens | Martinez-Rueda ou Weiler-Atherton en 2D, CSG sur maillages en 3D | O((n+k) log n) | Union de parcelles, découpage |
| Simplification | Douglas-Peucker, Visvalingam-Whyatt, simplification topologique, décimation par quadriques | O(n log n) | Niveaux de zoom, LOD |
| Offset | Buffer de lignes et polygones, squelette droit | O(n log n) | Zones tampons SIG |
| Mesures | Aire signée (formule du lacet), centroïde, moments, distances de Hausdorff et Fréchet | O(n) à O(n²) | Analyse spatiale |
| Géodésie | Haversine, Vincenty, Karney, projections directes et inverses | O(1) | SIG et cartes |

### Index spatiaux

- **R-tree** (avec chargement en masse STR) : l'index de référence pour les SIG et les tuiles vectorielles.
- **Quadtree / octree** : découpage régulier, adapté aux tuiles de carte et aux nuages de points.
- **k-d tree** : plus proches voisins en dimension modérée, utile en nD.
- **BVH** : lancer de rayons et sélection 3D dans le modeleur.
- **Grille uniforme et courbes de remplissage** (Z-order, Hilbert, geohash, H3) : partitionnement et tri pour le stockage et le réseau.

Tous les index exposent le même trait `SpatialIndex` (`insert`, `remove`, `query_aabb`, `nearest`, `within_radius`) pour pouvoir être interchangés et comparés par benchmark.

## Robustesse, tests, performance et documentation

La plupart des bugs d'une bibliothèque géométrique viennent de la virgule flottante ; la robustesse numérique se conçoit dès la phase 1, elle ne se rajoute pas à la fin.

### Robustesse numérique

- Ne jamais comparer deux flottants avec `==` : utiliser une tolérance relative et absolue, centralisée dans `Tolerance<T>`.
- Séparer **prédicats** (décisions : gauche/droite, dedans/dehors) et **constructions** (nouveaux points) ; seuls les prédicats doivent être exacts.
- Prédicats exacts adaptatifs (Shewchuk) ou arithmétique d'intervalles, avec repli sur des rationnels (`num-rational`) pour les cas dégénérés.
- Accrochage sur grille (snap rounding) pour les booléens et les données SIG.
- Traiter explicitement les dégénérescences : points confondus, segments colinéaires, polygones d'aire nulle, NaN et infinis.

### Stratégie de tests

- **Unitaires** : cas nominaux et cas limites pour chaque fonction publique.
- **Par propriétés** (`proptest`) : invariants comme aire(A ∪ B) = aire(A) + aire(B) − aire(A ∩ B), ou une rotation conserve les distances.
- **De référence** : comparer les résultats aux suites de tests de JTS/GEOS (format XML public) et à CGAL.
- **Fuzzing** (`cargo-fuzz`) : pour les parseurs WKT/WKB et les booléens.
- **Snapshots** (`insta`) : pour les sorties complexes (triangulations, maillages).
- **Doctests** : chaque exemple de documentation est compilé et exécuté.

### Performance

- Mesurer avant d'optimiser : benchmarks `criterion`, profils `flamegraph`, compteurs d'allocations.
- Types de base `Copy` et sans allocation ; `SmallVec` pour les petites collections.
- Disposition mémoire adaptée au cache (struct of arrays pour les gros jeux de points).
- SIMD derrière une feature, parallélisme `rayon` pour les traitements par lots.
- Objectifs chiffrés par phase, suivis en CI pour détecter les régressions.

### Documentation

- `README` avec un exemple en 10 lignes, guide d'architecture, décisions consignées en ADR (Architecture Decision Records).
- Chaque fonction publique : résumé, complexité, cas d'erreur, exemple ; formules en LaTeX via `katex` dans rustdoc.
- Exemples visuels : un dossier `examples/` qui exporte en SVG ou glTF pour vérifier à l'œil.

## Extension vers le SIG, la cartographie et la modélisation nD

La bibliothèque reste un noyau ; chaque application ajoute ses propres couches au-dessus, sans modifier le cœur.

### SIG Afrique

- **Systèmes de coordonnées** : WGS 84, UTM (zones 28 à 38 couvrent l'Afrique subsaharienne), projections nationales ; s'inspirer de PROJ et de la base EPSG.
- **Données** : OpenStreetMap, limites administratives, MNT (SRTM, Copernicus DEM), imagerie satellite ; formats GeoPackage, Shapefile, GeoTIFF, FlatGeobuf, GeoParquet.
- **Couches à ajouter** : raster (grilles, algèbre de cartes), analyse réseau (plus court chemin, isochrones), géocodage, édition topologique.
- **Contraintes locales** : fonctionnement hors ligne, connexions lentes, appareils modestes ; d'où l'importance des tuiles compactes et de la simplification.

### Application de cartes

- **Tuiles vectorielles** : format MVT/PMTiles, pyramide de zoom, découpage et simplification par niveau.
- **Rendu GPU** : triangulation des polygones, extrusion des lignes, étiquetage sans collision ; `wgpu` donne un rendu identique sur bureau, mobile et Web.
- **Navigation** : graphe routier, algorithmes A\* et Contraction Hierarchies, carte du réseau issue d'OSM.

### Modeleur 3D à nD

- **Noyau de modélisation** : B-Rep, opérations booléennes robustes, NURBS, historique paramétrique (arbre de construction).
- **Dimension N** : `Point<T, N>` générique dès la phase 1 ; polytopes, sections et projections pour visualiser la 4D et au-delà ; l'algèbre géométrique simplifie les rotations en nD.
- **Formats** : STEP et IGES pour l'échange CAO, glTF pour l'affichage, STL et 3MF pour l'impression.

### Pile multiplateforme commune

| Besoin | Option en Rust |
| --- | --- |
| Rendu 2D/3D | `wgpu` (Vulkan, Metal, DirectX, WebGPU) |
| Interface | `egui`, `iced`, `Slint` ou Tauri (Web + Rust) |
| Web | WebAssembly avec `wasm-bindgen` |
| Mobile | Android NDK et iOS via `cargo-ndk`, `uniffi` |
| Stockage spatial | SQLite + extension spatiale, GeoPackage, DuckDB spatial |

## Calendrier indicatif et ressources

À raison de 10 à 15 heures par semaine, compter environ 20 mois pour un noyau complet ; les durées sont des estimations à ajuster selon votre rythme.

*Diagram: Vingt mois en quatre étapes, chacune fermée par un critère de sortie (Calendrier indicatif · 4 étapes, 3 critères de passage)*

Le premier livrable utile (géométrie 2D compatible SIG) arrive vers le huitième mois ; il suffit déjà pour prototyper l'application de cartes.

### Livres de référence

- *Computational Geometry: Algorithms and Applications* — de Berg, Cheong, van Kreveld, Overmars : la base de la géométrie algorithmique.
- *Geometric Tools for Computer Graphics* — Schneider et Eberly : formules de distances et d'intersections en 2D et 3D.
- *Real-Time Collision Detection* — Christer Ericson : volumes englobants, BVH, GJK, robustesse.
- *Polygon Mesh Processing* — Botsch et al. : demi-arêtes, subdivision, décimation.
- *The NURBS Book* — Piegl et Tiller : courbes et surfaces libres.
- *Geometric Algebra for Computer Science* — Dorst, Fontijne, Mann : rotations et géométrie en nD.
- *Map Projections: A Working Manual* — John P. Snyder (USGS) : projections cartographiques.
- *Spatial Databases* — Rigaux, Scholl, Voisard : index et requêtes spatiales.

### Code à étudier

- **Rust** : `geo` et `geo-types` (SIG), `nalgebra` et `glam` (algèbre linéaire), `parry` (collisions), `spade` (Delaunay), `rstar` (R-tree), `robust` (prédicats de Shewchuk), `proj` (projections).
- **C/C++/Java** : GEOS et JTS (référence SIG), CGAL (géométrie exacte), OpenCascade (B-Rep et CAO), PROJ (géodésie).
- **Articles** : Shewchuk, *Adaptive Precision Floating-Point Arithmetic and Fast Robust Geometric Predicates* ; Martinez et al. sur les booléens de polygones ; spécification OGC *Simple Features Access*.

### Méthode d'apprentissage

- [ ] Lire le chapitre théorique, puis implémenter sans regarder le code existant.
- [ ] Comparer ensuite avec `geo`, CGAL ou GEOS et consigner les écarts dans un ADR.
- [ ] Visualiser chaque résultat (export SVG ou glTF) avant de passer à la suite.
- [ ] Publier la crate sur crates.io dès la phase 4 pour recevoir des retours.
