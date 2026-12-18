# ADR-0003 : Dimension statique et dynamique, transformations

> **Summary (EN)** — Static dimension with const generics (`Point<T, N>`, `Vector<T, N>`, `Matrix<T, R, C>` stored as arrays). Affine maps are stored as `(linear, translation)` to avoid `N + 1` in types. Projective maps take an explicit `M` checked by `const { assert!(M == N + 1) }`. A runtime-dimension variant (`PointD<T>`) is added at J11 for the nD modeller.

- **Statut** : accepté (2026-12-18)
- **Concerne** : `geom-linalg`, `geom-core`, plus tard le modeleur nD

## Contexte

- La dimension doit être générique dès J2.
- Une matrice homogène `Matrix<T, N+1, N+1>` demande `generic_const_exprs`, qui est instable et exclu par l'ADR-0001 (incohérence I3).
- Dans un modeleur nD, l'utilisateur choisit la dimension pendant l'exécution, ce que les const generics seuls ne savent pas représenter (incohérence I15).

## Options envisagées

1. **Types séparés par dimension** (`Point2`, `Point3`) : simples et rapides, mais tout le code est dupliqué et la nD devient impossible.
2. **Const generics seuls** : du code unique, aucune allocation, mais pas de dimension choisie à l'exécution.
3. **Const generics, plus une variante dynamique** : les deux usages sont couverts, au prix d'une seconde API, plus petite.

## Décision

Option 3.

- **Statique** : `Point<T, const N: usize>`, `Vector<T, N>` et `Matrix<T, R, C>`, stockés dans des tableaux : `[T; N]` pour `Point` et `Vector`, `[[T; R]; C]` pour `Matrix` (C colonnes de R éléments, ordre colonnes majeures). Alias `Point2<T>` et `Point3<T>`. Ces trois types sont **définis dans `geom-linalg`**, puisque les transformations s'appliquent aux points, et réexportés par `geom-core` et la façade.
- **Affine** : `Affine<T, N> { linear: Matrix<T, N, N>, translation: Vector<T, N> }`. La composition et l'inverse sont calculés sans matrice homogène.
- **Projective** : `Projective<T, const N: usize, const M: usize>`, qui stocke une `Matrix<T, M, M>` et vérifie `const { assert!(M == N + 1) }` à la compilation. Un alias `Projective3<T> = Projective<T, 3, 4>` est fourni.
- **Comportement commun** : un trait `Transform<T, N>` avec `apply_point` seulement, implémenté par les deux.
- **Vecteurs** : `Affine::apply_vector(v)` applique la partie linéaire, qui ne dépend pas de la position. Une transformation projective, elle, déforme un vecteur différemment selon l'endroit (pour f(x) = x / (x + 1), la différentielle f′(x) = 1 / (x + 1)² multiplie un vecteur par 1 en x = 0, mais par 1/4 en x = 1). `Projective` fournit donc `apply_vector_at(point, v)`, qui applique la différentielle au point donné, et pas d'`apply_vector`.
- **Dynamique (J11)** : `PointD<T>` et `VectorD<T>`, dont la dimension est fixée à la construction, avec conversions vers et depuis le statique. Le choix du stockage est reporté à J11 : `Vec<T>`, ou un tableau en ligne pour N ≤ 4 écrit à la main (pas de dépendance `smallvec` dans le noyau, voir ADR-0013).

## Conséquences

- Aucun `N + 1` dans les signatures, et tout compile en Rust stable.
- Les algorithmes 2D et 3D restent spécialisés par `impl` (par exemple `impl<T> Area for Polygon<T, 2>`). Seuls les algorithmes réellement génériques en N (boîtes englobantes, distances, enveloppe convexe nD) sont écrits une seule fois.
- La variante dynamique ne couvre que ce dont le modeleur nD a besoin ; elle ne duplique pas toute l'API.

## Résultats de J2

**Précisions sur la mise en œuvre**

- `Transform::apply_point` renvoie `Option<Point>` : une transformation projective envoie certains points à l'infini. Appelée directement, `Affine::apply_point` renvoie un `Point`.
- `(f * g)` applique `g` en premier, pour les transformations comme pour les quaternions.
- `Affine::apply_normal` transforme une normale par l'inverse transposée : `apply_vector` l'inclinerait si l'échelle n'est pas uniforme.
- `Matrix::inverse` renvoie `None` si la matrice est singulière aux arrondis près. Le critère est le conditionnement de Skeel, qui ne change pas avec l'unité de chaque ligne. `Lu::solve` ne détecte que les pivots exactement nuls et les débordements.
- `Qr::solve_least_squares` renvoie `None` si les colonnes sont dépendantes aux arrondis près, quelle que soit l'unité de chaque colonne.
- `UnitQuaternion::from_axis_angle` renvoie `None` pour un angle infini ou NaN : un `UnitQuaternion` est toujours de longueur 1.
- L'`assert!` sur M est évalué à la génération du code : `cargo build` et `cargo test` refusent un M faux, mais pas `cargo check`.

**Exactitude.** Sur 10⁵ cas par propriété et par dimension (2, 3, 4 et 6), avec un conditionnement inférieur à 10⁶, en `f64` :

| Propriété | Seuil du test |
|---|---|
| Produits, LU (`A x = b`), QR, SVD, valeurs propres, quaternions : erreur relative à la taille des opérandes | 10⁻¹² |
| `A · A⁻¹ = I`, conditionnement inférieur à 100 | 10⁻¹² |
| `A · A⁻¹ = I`, `det(AB) = det(A) det(B)`, aller-retour affine : erreur divisée par le conditionnement | 10⁻¹⁴ |

Les erreurs observées sont inférieures à ces seuils d'un facteur 10 au moins. La division par le conditionnement est nécessaire : à 10⁶, l'arrondi seul cause une erreur d'environ 10⁻¹⁰ sur `A · A⁻¹`, quel que soit l'algorithme. `nalgebra` sert de référence, comme dépendance de développement.
