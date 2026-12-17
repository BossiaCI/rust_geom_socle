# ADR-0013 : Écrire à la main ou réutiliser

> **Summary (EN)** — The `geom` kernel is written by hand (learning goal, rule R2); its only runtime dependencies are `num-traits` and `libm`, plus interop/format crates in `geom-io` behind features. The platform and the applications reuse the ecosystem (`wgpu`, `winit`, `egui`, `rusqlite`, …) under permissive licences only, so that the commercial dual licence (ADR-0010) remains possible. Both rules are enforced in CI.

- **Statut** : accepté (2026-12-17), déjà appliqué en CI
- **Concerne** : tout le dépôt

## Contexte

Le projet a deux objectifs qui tirent en sens inverse :

- apprendre la géométrie algorithmique en l'écrivant ;
- livrer trois applications utiles en environ 41 mois.

Tout écrire à la main est irréaliste (moteur graphique, SQLite, mise en forme du texte). Tout réutiliser vide le noyau de son intérêt.

## Options envisagées

1. **Tout écrire à la main** : délais intenables.
2. **Tout réutiliser** (`geo`, `nalgebra`, `rstar`…) : il ne reste rien à apprendre, et on dépend de choix extérieurs pour le cœur.
3. **Frontière nette** : le noyau est écrit à la main, la plateforme et les applications réutilisent.

## Décision

Option 3.

- **Noyau `geom`** : dépendances d'exécution limitées à `num-traits` et `libm`. `geom-io` peut, derrière des features, dépendre de bibliothèques de format et d'interopérabilité (`serde`, `geo-types`, `nalgebra`, `glam`, `mint`). Les dépendances de développement (`proptest`, `criterion`, bibliothèques de référence pour comparer les résultats) restent libres, puisqu'elles ne sont pas livrées.
- **Plateforme et applications** : réutilisation libre de crates matures (`wgpu`, `winit`, `egui`, `rusqlite`, `tiff`, `rustybuzz`…), à trois conditions :
  1. une licence permissive, sans copyleft, pour pouvoir proposer la licence commerciale (ADR-0010) ;
  2. une maintenance active ;
  3. une compatibilité avec la MSRV (ADR-0001).
- **Contrôle en CI** :
  - `scripts/check-layers.py` vérifie les arêtes internes et la liste blanche externe du noyau ;
  - `cargo-deny` (`deny.toml`) vérifie les licences et les sources (crates.io uniquement).

## Conséquences

- Chaque nouvelle dépendance du noyau demande de modifier la liste blanche, donc une revue explicite.
- Une crate copyleft (GPL, LGPL, MPL) est refusée, même dans les applications AGPL.
