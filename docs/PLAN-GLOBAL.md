# Plan global : du workspace aux trois applications

**Sources** : « Bibliothèque de géométrie en Rust — feuille de route complète » (vision et besoins des produits) et `PLAN.md` (plan détaillé du noyau `geom`, jalons J0 à J12, ADR 001 à 012).

Ce document fixe l'ordre d'ensemble du programme :

**environnement → noyau `geom` → plateforme commune → Application de cartes → SIG Afrique → Modeleur 3D à nD**

Il précise aussi, pour chaque étage, son contenu, ses critères de sortie et ce dont il dépend.

---

## 1. Vue d'ensemble

### 1.1 Les quatre étages

```
┌───────────────────────────────────────────────────────────────────────┐
│ APPLICATIONS          carto (cartes)   sig (SIG Afrique)   modeleur   │
├───────────────────────────────────────────────────────────────────────┤
│ OUTILS DE DONNÉES     osm-import → tiler → packager  (pipeline hors ligne) │
├───────────────────────────────────────────────────────────────────────┤
│ PLATEFORME COMMUNE    plat-app  plat-render  plat-text  plat-style    │
│ (non publiée)         plat-tiles  plat-data  plat-store  plat-raster  │
│                       plat-cmd  plat-net  plat-terrain                │
├───────────────────────────────────────────────────────────────────────┤
│ NOYAU `geom`          geom-num → geom-linalg → geom-core → geom-index │
│ (publié, no_std)      geom-topo  geom-algo  geom-curves  geom-geo     │
│                       geom-io  →  geom (façade)                       │
└───────────────────────────────────────────────────────────────────────┘
```

### 1.2 Règles de cohérence (valables pour tout le programme)

| # | Règle | Vérification |
|---|---|---|
| R1 | Les dépendances descendent uniquement : application → plateforme → noyau. Le noyau ne connaît ni wgpu, ni SQLite, ni l'interface. | `cargo deny` (règle `bans`) + script sur `cargo metadata` en CI |
| R2 | Le noyau `geom` est écrit à la main (objectif d'apprentissage). La plateforme et les applications **peuvent réutiliser l'écosystème** (`wgpu`, `egui`, `rusqlite`, `tiff`, `osmpbf`, `prost`, `rustybuzz`…). | ADR-013 |
| R3 | Un besoin géométrique découvert dans une application devient une issue `core-need` sur le noyau. Pas de géométrie « maison » dans l'application. | Revue de code |
| R4 | Une application = un cœur sans interface (testable sans affichage) + une couche d'interface fine + un binaire par plateforme. | Structure des crates |
| R5 | Le noyau suit SemVer et il est publié. Les applications ont chacune leur version (`carto 0.x`, `sig 0.x`, `modeleur 0.x`). | `cargo semver-checks` sur `geom` |
| R6 | Le hors-ligne passe d'abord. Les applications SIG et cartes fonctionnent sans réseau une fois les données installées. | Test de bout en bout en mode avion |
| R7 | La cible de référence est modeste : un Android d'entrée de gamme (2 à 3 Go de RAM, GPU Mali ou Adreno d'entrée de gamme, Android 10 ou plus récent) pour les cartes, un portable à 8 Go de RAM pour le SIG et le modeleur. | Banc de test physique |
| R8 | **Prêt pour la 3D dès le départ, livré plus tard.** Les données conservent le Z (ADR-005). La caméra utilise une matrice de projection générale, avec inclinaison et perspective. Le moteur de rendu a un tampon de profondeur. La sélection des tuiles passe par une interface qui recevra un volume de vue. La 3D n'est livrée qu'à l'étape 7 (§8). | Revue d'architecture à G0 et G3a (ADR-019) |

### 1.3 Pourquoi cet ordre d'applications

1. **Application de cartes en premier.** Elle a besoin du plus petit sous-ensemble du noyau : primitives 2D, découpage, simplification, triangulation, R-tree et Web Mercator. Ce sous-ensemble est disponible avec `geom 0.1`. Elle impose de construire le rendu GPU, le texte et la chaîne de tuiles, que le SIG réutilisera ensuite.
2. **SIG Afrique en second.** Il réutilise le moteur de rendu, les tuiles et les styles. Il exploite tout le noyau 2D : booléens, DE-9IM, buffer, systèmes de coordonnées africains. Il y ajoute le stockage, l'édition et le raster.
3. **3D géospatiale (carte 3D et SIG 3D) ensuite.** Elle arrive juste après le noyau 3D (J8 à J10), parce que c'est le moment où tous ses prérequis sont réunis. Justification détaillée au §8.1.
4. **Modeleur 3D à nD en dernier.** Il dépend des jalons 3D et nD du noyau (J8 à J11), qui viennent en dernier, et réutilise le rendu 3D (rendu plus solide après l'étape 3D géospatiale), la gestion annuler/rétablir et la coquille applicative.

> **Point de décision** : si le SIG est prioritaire pour des raisons de terrain, on peut inverser les étapes 4 et 5. Le coût supplémentaire est d'environ 1 mois, car le SIG doit alors construire seul le rendu et les tuiles.

---

## 2. Étape 1 : environnement et workspace (M0 à M1, environ 2 semaines, inclut J0)

### 2.1 Poste de développement (macOS)

| Élément | Détail |
|---|---|
| Chaîne de compilation | `rustup`, toolchain stable épinglée dans `rust-toolchain.toml` ; composants `rustfmt`, `clippy`, `llvm-tools-preview`, `rust-src` ; toolchain nightly installée à part (fuzzing, miri) |
| Cibles | `wasm32-unknown-unknown`, `aarch64-linux-android`, `armv7-linux-androideabi`, `aarch64-apple-ios`, `aarch64-apple-ios-sim`, `thumbv7em-none-eabihf` (vérification `no_std`) |
| Outils Cargo | `cargo-nextest`, `cargo-llvm-cov`, `cargo-deny`, `cargo-semver-checks`, `cargo-insta`, `cargo-fuzz`, `cargo-criterion`, `flamegraph`, `cargo-ndk`, `trunk` (Web), `cbindgen`, `uniffi-bindgen`, `cargo-dist` (distribution) |
| Éditeur | VS Code + rust-analyzer, CodeLLDB, Even Better TOML |
| Outils de référence (comparaison) | GDAL/OGR, GEOS, PROJ, GeographicLib, Qhull, QGIS (contrôle visuel SIG), Blender (contrôle visuel 3D), Android Studio et son émulateur, `sqlite3` |
| Matériel de test | 1 téléphone Android d'entrée de gamme réel (R7) ; la mesure de performance mobile ne se fait **jamais** uniquement sur émulateur |

### 2.2 Dépôt : monorepo avec deux workspaces Cargo

Le dossier actuel n'est pas encore un dépôt git. Première action : `git init`, puis la structure suivante.

```
rust_geom_socle/
├── docs/
│   ├── feuille-de-route.md          (document d'origine)
│   ├── PLAN.md                      (noyau)
│   ├── PLAN-GLOBAL.md               (ce document)
│   ├── adr/                         (0001-… décisions)
│   └── learning/                    (notes d'apprentissage et écarts avec geo/GEOS/CGAL)
├── geom/                            ── WORKSPACE 1 : noyau publié, no_std
│   ├── Cargo.toml                   ([workspace], lints, profils)
│   ├── crates/geom-num … geom-io, geom
│   ├── dev/geom-viz, dev/geom-testkit
│   ├── examples/  benches/  fuzz/
├── apps/                            ── WORKSPACE 2 : plateforme + applications, non publié
│   ├── Cargo.toml                   (dépend de ../geom par chemin)
│   ├── platform/plat-*
│   ├── tools/osm-import, tiler, packager
│   ├── carto/carto-core, carto-ui, carto-desktop, carto-web, carto-android
│   ├── sig/sig-core, sig-ui, sig-desktop
│   └── modeleur/modeleur-core, modeleur-ui, modeleur-desktop
├── data/
│   ├── manifests/*.toml             (URL + sha256 des jeux de test et de référence)
│   └── cache/                       (ignoré par git, rempli par le script)
├── scripts/                         (fetch-data, bench-compare, release)
└── .github/workflows/ ou .forgejo/workflows/
```

**Pourquoi deux workspaces.** Dans un même workspace, l'unification des features entre crates pourrait faire passer des dépendances `std` ou lourdes (`wgpu`) dans le noyau compilé. Avec deux workspaces, `geom` reste `no_std` et publiable, et la CI le vérifie isolément.

### 2.3 Intégration continue

| Pipeline | Contenu | Déclencheur |
|---|---|---|
| `geom-ci` | Celui de J0 : fmt, clippy `-D warnings`, nextest, `--no-default-features`, `wasm32`, `thumbv7em`, couverture, deny, doc | Chaque push |
| `apps-ci` | fmt, clippy, tests des cœurs sans interface, compilation desktop, Web et Android (`cargo ndk check`) | Chaque push |
| `nightly` | proptest étendu, jeux de référence (JTS, PROJ, GeographicLib, Qhull), fuzzing 1 h par cible, benchmarks comparés au précédent (seuil +10 %), tests de rendu de référence | Chaque nuit |
| `release` | `cargo semver-checks`, publication de `geom`, artefacts des applications (`cargo-dist`, APK, bundle Web) | Étiquette git |

### 2.4 Données de test

- Aucun jeu volumineux dans git. `scripts/fetch-data` télécharge, vérifie le `sha256` et met en cache. Sans argument, il liste les jeux ; `--group reference` ne prend que les jeux de test (sans les données cartographiques).
- Corpus initial :
  - extraits OSM (Geofabrik, instantanés du 1er janvier 2026) : Sénégal et Gambie, Côte d'Ivoire, Kenya ;
  - Natural Earth ;
  - limites administratives (geoBoundaries) ;
  - MNT Copernicus GLO-30 (dalles de Dakar, d'Abidjan et du mont Kenya) ;
  - tests XML de JTS, jeux de test de GeographicLib ;
  - 8 modèles 3D Thingi10K du domaine public. Les modèles de Stanford sont écartés : leur licence interdit l'usage commercial.
- Licences des données listées dans `data/manifests/LICENSES.md`, avec les règles d'ajout d'un jeu (ODbL pour OSM : attribution obligatoire dans les applications).

### 2.5 Méthode de travail

- **Rythme** : 12,5 h par semaine en 3 sessions, dont une consacrée chaque semaine aux tests et à la documentation.
- **Suivi** : un tableau de suivi (issues) avec les étiquettes `geom`, `plat`, `carto`, `sig`, `modeleur`, `core-need`, `adr`, `bug`, `perf`.
- **Revue de jalon** : démonstration visuelle (SVG, glTF ou capture d'écran), rétrospective d'une page, mise à jour du calendrier.
- **Décisions** : ADR (format défini en J0). Ceux qui s'ajoutent à `PLAN.md` :

| ADR | Décision |
|---|---|
| 013 | Réutilisation ou écriture maison : le noyau est écrit à la main ; la plateforme et les applications réutilisent les crates de l'écosystème. |
| 014 | Interface : `egui`/`eframe` pour les trois applications en version 1 (un seul savoir-faire, desktop et Web). Le moteur de rendu reste découplé, pour pouvoir l'intégrer plus tard dans une interface native Kotlin ou Swift (`uniffi`). |
| 015 | Rendu : `wgpu`, avec le moteur GL (GLES 3) en repli pour les Android sans Vulkan correct. |
| 016 | Styles cartographiques : sous-ensemble documenté de la spécification de style MapLibre, en JSON, pour réutiliser les styles existants. |
| 017 | Format des paquets hors ligne : PMTiles v3 (tuiles), index de recherche, `manifest.toml` signé (sha256). |
| 018 | Document du modeleur : format natif RON versionné, avec migrations. Export glTF, OBJ et STL. |
| 019 | Prêt pour la 3D (R8) : caméra `Camera { position, cap, inclinaison, projection }` dès `plat-render` ; tampon de profondeur toujours actif ; profondeur inversée (reverse-Z) ; coordonnées relatives à la caméra (f64 côté CPU, f32 côté GPU) ; interface `TileSelector` qui reçoit un volume de vue. |
| 020 | Format des tuiles d'altitude : grille d'altitudes quantifiée et compressée dans un PMTiles dédié ; maillage construit sur l'appareil (RTIN), pas de maillages pré-calculés. Réexaminé à T1. |
| 021 | Langues : code, rustdoc et commits en anglais ; README, guides et interfaces en anglais, français et portugais ; plans et ADR en français avec un résumé anglais (`docs/adr/0021-langues.md`). |
| 022 | Hébergement : dépôt GitHub public `rust_geom_socle`, CI GitHub Actions ; dépôt entreprise privé séparé (`docs/adr/0022-hebergement.md`). |

**Critères de sortie de l'étape 1** :
- les deux workspaces compilent et la CI passe en moins de 5 minutes sur un commit vide ;
- `scripts/fetch-data` récupère le corpus initial ;
- les ADR 001 à 020 sont rédigés ;
- `cargo ndk build` et `trunk build` produisent un « hello wgpu » (triangle coloré) sur Android et sur le Web.

Le dernier point écarte très tôt le risque principal de la chaîne mobile.

---

## 3. Étape 2 : noyau `geom` jusqu'à la version 0.1 (M1 à M11)

Le détail se trouve dans `PLAN.md`, jalons J1 à J7. Résumé :

| Jalon | Contenu | Mois | Utilisé par |
|---|---|---|---|
| J1 | Scalaires, tolérances, prédicats exacts | M1–M2 | Tous |
| J2 | Algèbre linéaire, transformations, quaternions | M2–M3 | Tous (rendu, caméras) |
| J3 | Primitives 2D, WKT, export SVG | M3–M4 | Cartes, SIG |
| J4 | Intersections, enveloppe, simplification, triangulation par oreilles, validation OGC, **`clip_by_rect`** | M4–M5 | Cartes (générateur de tuiles, remplissage GPU), SIG |
| J5 | R-tree, k-d tree, WKB, GeoJSON, Z/M | M5–M6 | Cartes (sélection, étiquettes), SIG |
| J6 | Overlay, booléens, DE-9IM, Delaunay contraint, buffer | M6–M9 | SIG (analyse, édition), cartes (triangulation robuste) |
| J7 | Ellipsoïdes, datums africains, projections, géodésie → **`geom 0.1`** | M9–M11 | Cartes (Web Mercator), SIG (systèmes de coordonnées) |

**Ce qui peut avancer pendant cette étape** : si une session se libère, on peut prototyper `osm-import` dès que J5 est terminé (lecture `osmpbf` vers GeoJSON). C'est un bon test d'intégration du noyau sur des données réelles.

**Porte G2 (M11)** : `geom 0.1` est publié sur crates.io.

---

## 4. Étape 3 : plateforme commune et outils de données (M11 à M13, puis enrichie au fil des applications)

### 4.1 Crates de la plateforme

| Crate | Responsabilité | Dépendances externes | Construit en | Utilisé par |
|---|---|---|---|---|
| `plat-app` | Coquille applicative : boucle d'événements (`eframe`/`winit`), **interfaces vers la plateforme** (fichiers, réseau, GPS, stockage), journalisation (`tracing`), configuration | `eframe`, `tracing` | M11 | Toutes |
| `plat-render` | Moteur `wgpu`. 2D : remplissage de polygones (triangulation par `geom-algo`), tracé de lignes épaisses (jointures et extrémités), icônes. 3D : maillages, caméras, grille, sélection par lancer de rayon. 3D géospatiale : relief, drapage, perspective. Rendu sans écran pour les tests. **Dès M11 : caméra et profondeur conformes à ADR-019** | `wgpu`, `bytemuck` | M11–M13 (2D, prêt pour la 3D), M27–M28 (3D), M29 (3D géospatiale) | Toutes |
| `plat-text` | Mise en forme du texte (`rustybuzz`), texte bidirectionnel (`unicode-bidi`), atlas de glyphes SDF, polices Noto. **Écritures africaines** : latin étendu (yoruba, wolof…), arabe, tifinagh, ge'ez (amharique), n'ko | `rustybuzz`, `unicode-bidi`, `ttf-parser` | M12 | Cartes, SIG |
| `plat-style` | Modèle de style (ADR-016), expressions selon le zoom, choix des étiquettes et de leurs priorités | `serde_json` | M12 | Cartes, SIG |
| `plat-tiles` | Calculs de tuiles (z/x/y, Web Mercator via `geom-geo`), codage et décodage MVT (`prost`), lecture et écriture PMTiles v3, cache LRU de tuiles décodées | `prost` | M11–M12 | Cartes, SIG, outils |
| `plat-net` | Téléchargement avec reprise, vérification des sommes de contrôle, file de synchronisation hors ligne | `ureq` | M14 | Cartes, SIG |
| `plat-data` | Modèle couches/entités : `Layer`, `Feature`, `Schema`, types d'attributs, sélection, interface `Dataset` (lecture, écriture, requêtes spatiales via `geom-index`) | — | M16 | SIG (et cartes plus tard) |
| `plat-store` | Adaptateurs `Dataset` : GeoPackage (`rusqlite`, avec son index R-tree), GeoJSON, Shapefile, FlatGeobuf | `rusqlite`, `shapefile`, `flatgeobuf` | M16–M17 | SIG |
| `plat-raster` | GeoTIFF (`tiff`), grilles, MNT, ombrage, pente, statistiques zonales, **analyses 2,5D** (profil, visibilité, déblai/remblai, courbes de niveau) | `tiff` | M20–M22 | SIG, `plat-terrain` |
| `plat-terrain` | Tuiles d'altitude (ADR-020), maillage par tuile (RTIN avec tolérance d'erreur), bordures verticales contre les fissures entre tuiles (jupes), requête d'altitude, intersection rayon-relief | — | M28–M29 | Cartes 3D, SIG 3D |
| `plat-cmd` | Commandes annuler/rétablir (patron Command), regroupement, journal | — | M18 | SIG, modeleur |

### 4.2 Outils de données (pipeline hors ligne, en ligne de commande)

```
OSM .pbf ──osm-import──► GeoPackage thématique ──tiler──► PMTiles ──packager──► paquet pays
 (Geofabrik)   (filtre de tags,          (reprojection, découpage,    (tuiles + index de
               validation, réparation)    simplification, MVT)         recherche + manifeste)
```

| Outil | Étapes internes (crates `geom` utilisés) | Critère de sortie |
|---|---|---|
| `osm-import` | Lecture `osmpbf`, assemblage des multipolygones (`geom-core`), `validate()` et réparation (`geom-algo`), écriture GeoPackage | Sénégal importé en moins de 10 min ; 0 géométrie invalide en sortie ; rapport des réparations |
| `tiler` | Reprojection Web Mercator (`geom-geo`), découpage par tuile avec marge (`clip_by_rect`), simplification par zoom (Douglas-Peucker / Visvalingam), quantification sur 4096, filtrage des petites entités, codage MVT, PMTiles | Pyramide z0–14 du Sénégal ; tuiles de 500 Ko au plus ; affichage correct dans un lecteur PMTiles de référence (MapLibre) |
| `packager` | Index de recherche par nom (normalisation des accents, préfixes), `manifest.toml` signé, découpage par région | Taille du paquet Sénégal mesurée (objectif initial 150 Mo au plus, à ajuster après mesure) |

**Porte G3a (M13)** : `tiler` produit des PMTiles du Sénégal que MapLibre affiche correctement, et `plat-render` affiche ces tuiles en filaire sur desktop et Web. **Revue R8** : la caméra accepte déjà une inclinaison non nulle en mode débogage, sans casser le rendu (même si la sélection des tuiles reste naïve).

---

## 5. Étape 4 : Application de cartes `carto` (M13 à M16)

### 5.1 Vision et cas d'usage

Une carte vectorielle **hors ligne**, légère, lisible sur un téléphone modeste. Cas d'usage :
- se repérer sans réseau ;
- chercher un lieu (quartier, marché, centre de santé) ;
- voir sa position GPS ;
- télécharger le paquet d'un pays une seule fois (par Wi-Fi).

### 5.2 Architecture

| Crate | Rôle |
|---|---|
| `carto-core` | État de la carte (caméra, paquets installés, recherche, position), logique sans interface, testable sans affichage |
| `carto-ui` | Vues `egui` : carte, barre de recherche, gestion des paquets |
| `carto-desktop`, `carto-web`, `carto-android` | Binaires par plateforme ; implémentations des interfaces vers la plateforme (GPS Android via JNI, fichiers) |

### 5.3 Jalons

| Jalon | Contenu | Mois | Critères de sortie |
|---|---|---|---|
| C1 : afficheur de tuiles | Caméra (déplacement, zoom continu, rotation), chargement PMTiles, cache, rendu des polygones et lignes | M13–M14 | 60 i/s sur desktop sur le Sénégal ; pas de fissure entre tuiles ; consommation mémoire stable après 10 min de navigation |
| C2 : rendu stylé et étiquettes | Application du style (ADR-016), tracé des lignes (jointures), icônes, étiquettes avec détection des collisions (R-tree en espace écran), étiquettes le long des routes | M14–M15 | Rendu comparé à MapLibre sur 20 vues de référence (inspection visuelle + rendu de référence) ; étiquettes arabes et ge'ez correctement mises en forme |
| C3 : hors ligne, recherche, GPS | Gestion des paquets (`plat-net`, téléchargement avec reprise), recherche, position GPS, attribution OSM | M15 | Fonctionne entièrement en mode avion ; recherche en moins de 100 ms ; reprise de téléchargement après coupure |
| C4 : mobile et Web, bêta | Optimisation sur l'Android de référence (R7), version Web, distribution APK | M15–M16 | ≥ 30 i/s sur l'Android de référence ; démarrage à froid en moins de 3 s ; moins de 300 Mo de RAM ; APK de moins de 30 Mo (hors données) |

**Porte G3 (M16)** : `carto 0.1` bêta, testée sur le terrain par au moins 3 personnes.

**Plus tard dans le programme** : carte en 3D (inclinaison, relief, bâtiments extrudés), au jalon C5, à l'étape 7 (§8).

**Version 2 (après le programme)** : itinéraires (graphe routier OSM, A*, puis Contraction Hierarchies dans un crate `plat-graph`), isochrones, mises à jour différentielles des paquets, couche de saisie de données.

---

## 6. Étape 5 : SIG Afrique `sig` (M16 à M23)

### 6.1 Vision et cas d'usage

Un SIG de bureau **hors ligne** pour les administrations, les ONG et les bureaux d'études. Cas d'usage de référence (un jeu de données réel par cas) :

1. **Cadastre et parcelles** : édition topologique, absence de chevauchement, surfaces géodésiques.
2. **Carte sanitaire** : zones tampons autour des centres de santé, population couverte (croisement avec les limites administratives).
3. **Agriculture et environnement** : MNT, pentes, statistiques par zone.

### 6.2 Architecture

| Crate | Rôle |
|---|---|
| `sig-core` | Projet (couches, système de coordonnées du projet, styles), langage d'expressions pour les sélections (filtrage attributaire simple), traitements (fonctions pures qui appellent `geom-algo`), validation topologique |
| `sig-ui` | Vues `egui` : carte (réutilise `plat-render`, `plat-style`, `plat-text`), panneau des couches, table attributaire, boîte à outils, éditeur |
| `sig-desktop` | Binaire desktop (macOS, Windows, Linux). Version Web en lecture seule plus tard |

### 6.3 Jalons

| Jalon | Contenu | Mois | Critères de sortie |
|---|---|---|---|
| S1 : visualiseur multi-formats | Ouverture GeoPackage, GeoJSON, Shapefile, GeoTIFF (`plat-store`) ; couches ; **reprojection à la volée** (`geom-geo`) ; table attributaire ; identification au clic | M16–M17 | GeoPackage de 1 M d'entités ouvert en moins de 5 s ; identification en moins de 50 ms ; reprojection Arc 1950 / UTM 35S → WGS 84 avec un écart à PROJ inférieur à 1 mm (mêmes paramètres) |
| S2 : requêtes et analyse | Sélection attributaire (expressions) et spatiale (prédicats DE-9IM), buffer, intersection, union, regroupement par attribut, différence, mesures géodésiques, statistiques, couches résultats enregistrables | M17–M19 | Résultats équivalents à QGIS/GEOS sur 30 cas de référence (comparaison normalisée de `PLAN.md` §J6) ; traitement de 100 k parcelles en moins de 30 s |
| S3 : édition topologique | Création et modification (sommets, découpe, fusion), accrochage (R-tree), règles topologiques (pas de chevauchement, pas de trou), validation OGC, annuler/rétablir (`plat-cmd`) | M19–M20 | Après 1 000 opérations d'édition scriptées, la couche reste valide et sans chevauchement ; annuler et rétablir sont exacts (égalité bit à bit avec l'état antérieur) |
| S4 : raster, MNT et **analyses 2,5D** | Affichage MNT, ombrage, pente et orientation, statistiques zonales (raster × polygones). **Analyses 2,5D, affichées en 2D** : profil en long le long d'une ligne (avec graphique), bassin de visibilité (implantation d'antennes, points d'observation), volumes de déblai et remblai entre deux surfaces, courbes de niveau (marching squares), MNT triangulé (TIN) à partir de points cotés (Delaunay contraint J6, auquel on ajoute le Z) | M20–M22 | Pente et ombrage équivalents à `gdaldem` à 1e-6 près ; statistiques zonales égales à celles de GDAL/QGIS ; bassin de visibilité identique à `gdal_viewshed` sur au moins 99 % des cellules ; courbes de niveau cohérentes avec `gdal_contour` ; volumes à 0,1 % près d'un calcul de référence |
| S5 : export et paquet terrain, bêta | Export GeoPackage, GeoJSON, CSV ; mise en page simple (PNG/SVG avec légende, échelle, nord) ; **export d'un paquet PMTiles lisible par `carto`** (réutilise `tiler`) | M22–M23 | Un projet du cas d'usage n° 2 produit de bout en bout, en mode avion ; le paquet exporté s'ouvre dans `carto` |

**Porte G4 (M23)** : `sig 0.1` bêta, avec les 3 cas d'usage démontrés.

> Les analyses 2,5D sont placées en S4, avant toute vue 3D, parce qu'elles ne demandent que le raster et la géométrie 2D. Elles apportent tôt une forte valeur sur le terrain (télécoms, hydrologie, travaux publics). La vue 3D les rendra ensuite plus parlantes (§8, T4).

**Plus tard dans le programme** : SIG 3D, jalon T4, à l'étape 7 (§8).

**Version 2** : saisie mobile sur le terrain (synchronisée avec le GeoPackage), isochrones (avec `plat-graph`), indices de végétation sur imagerie satellite, géocodage, extensions scriptables.

---

## 7. Étape 6 : noyau `geom` 0.2 en 3D (M23 à M28)

Le détail est dans `PLAN.md`, jalons J8 à J10 :

- **J8** : primitives 3D, `insphere`, intersections (Möller-Trumbore, SAT, GJK/EPA), BVH, OBJ/STL/glTF ; **`Frustum` et `Heightfield`**, nécessaires à la 3D géospatiale ;
- **J9** : DCEL, validité des maillages, subdivision, décimation, CSG de démonstration ;
- **J10** : Bézier, B-splines, NURBS, tessellation.

En parallèle, le côté 3D de `plat-render` (pipeline de maillages, éclairage simple, sélection par lancer de rayon via le BVH) commence à M27, pour valider J8 et J9 visuellement.

**Porte G5 (M28)** : `geom 0.2` publié ; démonstration OBJ → décimation → subdivision → glTF.

---

## 8. Étape 7 : 3D géospatiale, carte 3D et SIG 3D (M28 à M32)

### 8.1 Quand intégrer chaque brique 3D, et pourquoi

Recommandation : **préparer tôt, livrer quand les prérequis se rejoignent.** La 3D géospatiale ne forme pas un bloc unique. Elle est découpée en briques, et chacune est placée au premier moment où ses prérequis existent déjà dans le noyau ou la plateforme. Ainsi on ne recode pas de façon provisoire ce que le noyau fournira plus tard (règle R3).

| Brique 3D | Prérequis | Disponible dès | **Moment retenu** | Justification |
|---|---|---|---|---|
| **0. Fondations prêtes pour la 3D** : Z conservé, caméra perspective, profondeur, `TileSelector` (R8, ADR-019) | J2, ADR-005 | M3 | **M0–M13**, pendant l'environnement et la plateforme | Presque gratuit au départ. L'ajouter après coup obligerait à refondre le moteur de rendu et la caméra de `carto` et de `sig`. |
| **1. Analyses 2,5D sur MNT** : profil, visibilité, déblai/remblai, courbes de niveau, TIN | `plat-raster`, Delaunay J6 | M20 | **S4 (M20–M22)** | Aucun rendu 3D nécessaire, et une forte valeur sur le terrain. |
| **2. Pipeline de relief** : tuiles d'altitude, maillage RTIN | `plat-raster` (S4), `tiler`, `Heightfield` (J8) | M28 | **T1 (M28–M29)** | Réutilise la lecture des MNT de S4 et l'intersection rayon-relief de J8. |
| **3. Rendu géospatial 3D** : inclinaison, sélection des tuiles dans le volume de vue, drapage | `Frustum`, BVH (J8), rendu 3D de `plat-render` (M27–M28) | M28 | **T2 (M29)** | Le découpage par volume de vue et la sélection 3D viennent de J8. Le faire avant J8 reviendrait à les coder deux fois. |
| **4. Carte 3D** (`carto` C5) : inclinaison, relief, bâtiments extrudés | Briques 2 et 3 | M29 | **T3 (M30)** | Petit incrément une fois le moteur en place. |
| **5. SIG 3D** (`sig` T4) : vue 3D du projet, Z, extrusion, mesures 3D, sélection 3D | Briques 2 à 4, `plat-data` | M30 | **T4 (M30–M32)** | Réutilise tout ce qui précède. Les analyses S4 y prennent leur pleine valeur visuelle. |
| **6. Nuages de points LAS/LAZ** (option) | Octree J8, rendu de points avec niveaux de détail | M28 | **T4, en option** (M31–M32) | Seulement s'il reste du temps à T4. Sinon, version 2. |
| **7. Globe (ECEF), 3D Tiles, CityGML** | Tout ce qui précède, géodésie J7 | — | **Version 2** | Gros chantier, faible priorité pour les cas d'usage de référence. |

**Pourquoi ne pas faire plus tôt** (par exemple juste après la bêta `carto`, vers M16) :
- il faudrait coder le découpage par volume de vue, la sélection par lancer de rayon et le relief sans J8, ce qui ferait double emploi ;
- le SIG serait repoussé d'environ 5 mois ;
- les performances sur mobile ne seraient même pas encore établies pour la carte 2D.

**Pourquoi ne pas faire plus tard** (après le modeleur, vers M39) :
- tous les prérequis sont réunis à M28 : J8, rendu 3D et raster ;
- sinon, `carto` et `sig` resteraient environ 16 mois sans nouvelle version ;
- les cas difficiles de la 3D géospatiale (précision à grande échelle, niveaux de détail, gros volumes) renforcent `plat-render` 3D avant le modeleur, qui en profite directement.

> **Variante** : si le modeleur devient prioritaire, l'étape 7 peut passer après lui sans coût technique, car les prérequis restent les mêmes. Seul le délai de mise à disposition pour les utilisateurs des cartes et du SIG change.

### 8.2 Jalons

| Jalon | Contenu | Mois | Critères de sortie |
|---|---|---|---|
| T1 : pipeline de relief | `tiler --dem` : MNT Copernicus GLO-30 → tuiles d'altitude quantifiées (ADR-020, PMTiles) ; `plat-terrain` : maillage RTIN par tuile selon une tolérance d'erreur, bordures anti-fissures, requête d'altitude, intersection rayon-relief (`Heightfield` J8) | M28–M29 | Erreur verticale du maillage inférieure à la tolérance demandée (par exemple 2 m à z12) par rapport au MNT ; aucune fissure entre tuiles ; taille des paquets de relief Sénégal et Kenya mesurée et documentée |
| T2 : rendu géospatial 3D | Caméra (cap, inclinaison, altitude) ; sélection des tuiles par erreur en espace écran dans le volume de vue (`Frustum` J8) ; niveaux de zoom mélangés selon la distance ; coordonnées relatives à la caméra et profondeur inversée (ADR-019) ; drapage des tuiles vectorielles et raster sur le relief (rendu en texture par tuile) ; brouillard et horizon | M29 | Pas de tremblement des sommets au zoom 18, pas de clignotement de profondeur ; 60 i/s sur desktop à 60° d'inclinaison ; sortie identique en rendu sans écran sur les vues de référence |
| T3 : carte 3D (`carto` C5) | Inclinaison jusqu'à 60° (geste à deux doigts), relief optionnel (paquet relief séparé), bâtiments extrudés (`height`, `building:levels` d'OSM, sinon valeur par défaut), étiquettes en perspective avec occlusion. **Mode économie** : retour automatique en 2D si les performances tombent sous le seuil | M30 | Sur l'Android de référence : 30 i/s ou plus en 2,5D (bâtiments sans relief), 20 i/s ou plus avec relief, sinon bascule automatique ; mémoire à moins de 400 Mo ; desktop et Web à 60 i/s |
| T4 : SIG 3D (`sig`) | Vue 3D synchronisée avec la vue 2D ; affichage des géométries avec Z ; extrusion par attribut (hauteur des bâtiments, population…) ; drapage des couches et des rasters ; sélection et identification 3D (rayon contre relief et BVH des objets) ; mesures 3D (distance inclinée, surface réelle sur le relief) ; visualisation 3D des analyses S4 (bassin de visibilité drapé, profil) ; export glTF de la scène. **Option** : nuages de points LAS/LAZ (crate `las`, octree J8, niveaux de détail) | M30–M32 | Sélection en moins de 10 ms ; surface réelle sur relief à 0,5 % près de GDAL/QGIS ; scène glTF exportée valide (`gltf-validator`) ; option nuages de points : 10 M de points à 30 i/s sur desktop |

**Porte G5b (M32)** : `carto 0.2` (3D) et `sig 0.2` (3D) publiés.

---

## 9. Étape 8 : Modeleur 3D à nD `modeleur` (M32 à M39)

### 9.1 Vision

Un modeleur pédagogique et technique. Il modélise des maillages et des surfaces libres en 3D, puis **explore la dimension N** : polytopes 4D et au-delà, rotations dans les plans, coupes et projections.

### 9.2 Architecture

| Crate | Rôle |
|---|---|
| `modeleur-core` | Document (scène, objets, matériaux simples), commandes (`plat-cmd`), pile de modificateurs non destructifs, sérialisation RON versionnée (ADR-018) |
| `modeleur-ui` | Vue 3D (`plat-render` 3D), outil de manipulation, panneaux d'objets et de propriétés, modes d'édition |
| `modeleur-desktop` | Binaire desktop |

### 9.3 Jalons

| Jalon | Contenu | Mois | Critères de sortie |
|---|---|---|---|
| M1 : vue 3D et scène | Caméra orbitale, grille, primitives (J8), sélection par BVH, outil de manipulation (déplacement, rotation, échelle), annuler/rétablir, sauvegarde et ouverture, export glTF | M32–M33 | Sélection en moins de 5 ms sur 1 M de triangles ; aller-retour sauvegarde/ouverture sans perte ; glTF exporté validé par `gltf-validator` |
| M2 : édition de maillages | Sélection de sommets, d'arêtes et de faces (DCEL J9), extrusion, découpe, fusion ; subdivision, décimation ; affichage des défauts (arêtes non variétés, bords) ; import OBJ/STL | M33–M35 | Le maillage reste valide après chaque opération (critère de J9) ; 20 modèles de référence importés, édités et exportés |
| M3 : courbes et surfaces | Édition de courbes et surfaces NURBS (points de contrôle, poids), révolution, extrusion, tessellation adaptative en direct | M35–M36 | Aperçu interactif (moins de 16 ms) pour une surface 20 × 20 points de contrôle |
| M4 : pile de modificateurs | Opérations non destructives (subdivision, décimation, miroir, réseau) réévaluées à la demande ; ce n'est pas encore un historique paramétrique complet (reporté) | M36 | Changer un paramètre amont réévalue correctement toute la pile ; 0 fuite mémoire sur 1 000 réévaluations |
| **J11 noyau** | Dimension dynamique, prédicats nD, Quickhull et Delaunay nD (`PLAN.md`) | M36–M38 | Ceux de `PLAN.md` |
| M5 : mode nD | Polytopes réguliers 4D (tesseract, 16-cellules, 24-cellules, 120 et 600 cellules) et en dimension N, rotations par plan (rotors), projections perspective et stéréographique, coupes par hyperplan animées, export glTF de la projection 3D | M38–M39 | 60 i/s pour le 120-cellules en rotation ; volume nD des polytopes conforme aux formules analytiques |

**Porte G7 (M39)** : `modeleur 0.1` bêta (3D + nD) et `geom 0.3` publiés.

**Reporté** : CSG robuste, B-Rep complet, historique paramétrique, STEP/IGES, impression 3MF.

---

## 10. Étape 9 : performance, portabilité, consolidation 1.0 (M39 à M41)

- **J12 du noyau** (`PLAN.md`) : SIMD, `rayon`, `no_std` embarqué, FFI C, démonstration Wasm, `miri`.
- **Applications** :
  - profilage sur les scénarios réels (navigation `carto` en 2D et en 3D, traitement `sig`, vue 3D `sig`, édition `modeleur`) ;
  - budgets mémoire et temps de trame suivis en CI (rendu sans écran + mesures).
- **Stabilisation** :
  - gel de l'API `geom 1.0`, avec la liste des changements incompatibles accumulés ;
  - documentation complète (guide d'architecture, tutoriels, exemples visuels) ;
  - sorties finales : `carto 1.0` (APK + Web), `sig 1.0` (installateurs desktop), `modeleur 1.0`.

**Porte G8 (M41)** : `geom 1.0`, les trois applications en version 1.0 (avec la 3D pour `carto` et `sig`).

---

## 11. Calendrier global

Base de calcul : 12,5 h par semaine, soit environ 54 h par mois, environ 2 200 h sur 41 mois. Par rapport à la version sans 3D géospatiale : environ +1 mois pour les analyses 2,5D (S4) et +4 mois pour l'étape 7.

| Mois | Étape | Livrable / porte |
|---|---|---|
| M0–M1 | 1. Environnement + J0 (prêt pour la 3D, R8) | **G0** : dépôt, CI, « hello wgpu » sur Android et Web, avec profondeur |
| M1–M3 | 2. Noyau J1–J2 | **G1** : fondations validées |
| M3–M11 | 2. Noyau J3–J7 | **G2** : `geom 0.1` publié |
| M11–M13 | 3. Plateforme 2D (caméra prête pour la 3D) + outils de données | **G3a** : PMTiles du Sénégal produits et affichés ; revue R8 |
| M13–M16 | 4. Application de cartes (2D) | **G3** : `carto 0.1` bêta |
| M16–M23 | 5. SIG Afrique (+ `plat-data`, `plat-store`, `plat-cmd`, `plat-raster`), **analyses 2,5D en S4** | **G4** : `sig 0.1` bêta |
| M23–M28 | 6. Noyau J8–J10 (+ `Frustum`, `Heightfield`) + rendu 3D | **G5** : `geom 0.2` |
| M28–M32 | **7. 3D géospatiale** : relief, rendu géospatial 3D, carte 3D, SIG 3D | **G5b** : `carto 0.2` et `sig 0.2` en 3D |
| M32–M36 | 8. Modeleur M1–M4 | **G6** : modeleur 3D utilisable |
| M36–M39 | 8. Noyau J11 + modeleur M5 | **G7** : `geom 0.3`, `modeleur 0.1` |
| M39–M41 | 9. J12 + consolidation | **G8** : versions 1.0 |

Leviers si le temps disponible change :

- **À 20 h par semaine**, le programme passe à environ 26 mois.
- **Pour réduire d'environ 5 mois** : repousser le mode nD (M5 + J11) après la v1.
- **Pour réduire d'environ 2 mois de plus** : en T4, ne livrer que la vue 3D et les mesures, et repousser les nuages de points et l'extrusion par attribut.
- **Pour livrer plus tôt** : `carto` peut commencer avec `geom 0.1-alpha` dès M9, car J7 n'est nécessaire que pour Web Mercator, qui se code en une semaine.
- **À ne pas faire** : livrer la carte 3D avant G5 (M28). Voir §8.1.

Chaque porte ouvre la suivante. On ne la franchit que si ses critères de sortie sont atteints. Sinon, l'étape en cours est prolongée et le calendrier est mis à jour, sans sauter à la suite.

---

## 12. Qualité et tests au niveau des applications

| Type de test | Outil | Applications |
|---|---|---|
| Tests du cœur sans interface (logique, commandes, traitements) | `nextest`, `proptest` | Toutes |
| Tests de rendu de référence : rendu sans écran wgpu, comparaison d'image avec tolérance | `plat-render` + `image-compare` | Toutes |
| Scénarios de bout en bout scriptés (ouvrir, traiter, exporter) | Harnais maison sur `*-core` | Toutes |
| Performance : temps de trame, mémoire, démarrage | `criterion`, traces `tracing`, mesures sur l'Android réel | `carto` en priorité |
| Fuzzing des lecteurs de fichiers | `cargo-fuzz` (GeoPackage, Shapefile, OBJ, PMTiles, RON) | Toutes |
| Tests terrain | 3 à 5 utilisateurs par bêta, formulaire de retour | `carto`, `sig` |

Définition de « terminé » pour une fonctionnalité d'application :
- testée sans interface ;
- couverte par un test de rendu si elle est visuelle ;
- documentée dans le guide utilisateur ;
- sans régression de performance de plus de 10 %.

---

## 13. Registre des risques du programme

| Risque | Probabilité | Impact | Atténuation |
|---|---|---|---|
| Retard du noyau (booléens J6) qui bloque le SIG | Élevée | Élevé | `carto` ne dépend pas de J6 ; plan B `i_overlay` (`PLAN.md`) ; S2 peut démarrer sur buffer et DE-9IM si les booléens tardent |
| `wgpu` instable sur les Android d'entrée de gamme | Moyenne | Élevé | « Hello wgpu » sur l'appareil réel dès G0 ; repli GL (ADR-015) ; tests sur 2 ou 3 modèles d'appareils |
| Mise en forme du texte des écritures africaines (arabe, ge'ez, n'ko) | Moyenne | Moyen | `rustybuzz` + polices Noto ; vues de référence par écriture dans les tests de rendu |
| Taille des paquets hors ligne trop grande | Moyenne | Élevé | Filtrage par zoom, quantification, découpage par région ; mesure dès G3a |
| Dispersion entre trois applications | Élevée | Élevé | Une seule application active à la fois (ordre du §1.3) ; le reste attend sa porte |
| Interface `egui` insuffisante pour un SIG ou un modeleur riche | Moyenne | Moyen | Moteur de rendu découplé (ADR-014) ; réévaluation à G4 (`iced`, `Slint`, interface native) |
| Fatigue sur 36 mois | Moyenne | Élevé | Une version publique tous les 3 à 6 mois ; démonstrations visuelles à chaque jalon ; utilisateurs de terrain dès M16 |
| Licences des données (ODbL) et des dépendances | Faible | Moyen | `cargo deny` (licences) ; attribution OSM affichée dans les applications ; manifeste des licences des données |
| Précision flottante en 3D à grande échelle (tremblement des sommets, clignotement de profondeur) | Élevée | Moyen | ADR-019 dès M11 (coordonnées relatives à la caméra, profondeur inversée) ; critère de sortie T2 au zoom 18 |
| Carte 3D trop lente sur Android d'entrée de gamme | Élevée | Moyen | Relief en option et en paquet séparé ; mode économie avec bascule automatique en 2D (T3) ; la 2D reste l'expérience par défaut sur mobile |
| Taille des paquets de relief | Moyenne | Moyen | Quantification et tolérance d'erreur RTIN réglables ; relief limité à z12 sur mobile ; mesure à T1 |
| Tentation de lancer la 3D trop tôt (dispersion) | Moyenne | Élevé | Tableau §8.1 : aucune brique 3D livrée avant que ses prérequis soient en place ; seule la préparation (R8) est autorisée avant M28 |

---

## 14. Prochaines actions (semaines 1 et 2)

1. `git init` ; déplacer les documents dans `docs/` ; créer les dossiers `geom/` et `apps/` du §2.2.
2. Installer la chaîne de compilation, les cibles et les outils du §2.1.
3. Workspace `geom/` : crates vides, `[workspace.lints]`, `#![no_std]`, pipeline `geom-ci`.
4. Workspace `apps/` : `plat-app` minimal + « hello wgpu » **avec tampon de profondeur et caméra perspective** (R8) ; compilation Android (`cargo ndk`) et Web (`trunk`) ; pipeline `apps-ci`.
5. Rédiger les ADR 001 à 020 (une demi-page chacun).
6. `scripts/fetch-data` + manifestes du corpus initial.
7. Lancer J1 (`geom-num`).
