# ADR-0010 : Licences, éditions communautaire et entreprise, titulaire des droits

> **Summary (EN)** — Open-core model. The `geom` kernel is MIT OR Apache-2.0. The platform, tools and the three applications (community edition) are AGPL-3.0-only, also offered under a commercial license. Enterprise modules live in a separate private repository under a proprietary license. Contributions require a CLA. Copyright: Jean-Christophe Bossia Daha and contributors, to be assigned to a company once it exists.

- **Statut** : accepté (2026-12-17). Remplace l'ADR-010 initial de `PLAN.md` (« MIT/Apache-2.0 pour tout »).
- **Concerne** : tout le dépôt, et le futur dépôt entreprise.
- **Avertissement** : ceci est une décision d'ingénierie, pas un avis juridique. Il faut faire valider le CLA, la licence commerciale et la stratégie de marque par un juriste avant la première vente ou la première contribution externe.

## Contexte

L'objectif est d'avoir une **édition communautaire** ouverte et une **édition entreprise** payante de l'écosystème (noyau, cartes, SIG, modeleur). Trois contraintes :

1. Le noyau doit être adopté largement, y compris par d'autres projets Rust. Dans l'écosystème Rust, la norme est la double licence MIT/Apache.
2. Personne ne doit pouvoir revendre les applications sous forme fermée, ni sous forme de service en ligne, sans contrepartie.
3. On doit pouvoir vendre une licence commerciale (double licence) aux organisations qui refusent le copyleft. Pour cela, il faut détenir ou maîtriser les droits sur tout le code.

## Options envisagées

1. **Tout en permissif (Apache-2.0)** : adoption maximale, mais un concurrent peut sortir un produit fermé dérivé. Seuls la marque et les modules entreprise différencient.
2. **Applications en MPL-2.0** : copyleft limité aux fichiers modifiés. Protection faible, et la double licence perd l'essentiel de son intérêt.
3. **Noyau permissif + applications en AGPL-3.0 + modules entreprise propriétaires** (open core avec double licence) : c'est le modèle de GitLab, Grafana ou Metabase.

## Décision

L'option 3 est retenue.

| Composant | Édition | Licence | Dépôt |
|---|---|---|---|
| Noyau `geom/` (tous les crates `geom-*`) | Communautaire | **MIT OR Apache-2.0** | Public `rust_geom_socle` |
| Plateforme `plat-*`, outils de données, `carto`, `sig`, `modeleur` (`apps/`) | Communautaire | **AGPL-3.0-only**, ou licence commerciale (double licence) | Public `rust_geom_socle` |
| Modules entreprise | Entreprise | **Licence commerciale propriétaire** | Privé (par exemple `rust_geom_socle-enterprise`) |

### Ce qui relève de l'édition entreprise

Critère : la fonctionnalité sert une **organisation** (plusieurs utilisateurs, administration, conformité), pas une personne seule. On parle d'open core « selon l'acheteur ».

| Communautaire (complète et utile seule) | Entreprise |
|---|---|
| Toutes les fonctionnalités mono-utilisateur, hors ligne compris | Serveur multi-utilisateurs, édition collaborative, synchronisation des GeoPackage terrain |
| Tous les formats ouverts (GeoPackage, GeoJSON, Shapefile, PMTiles…) | Connecteurs d'entreprise (PostGIS en grappe, Oracle Spatial, services ArcGIS) |
| Analyses, édition topologique, 2D et 3D | Authentification unique (SSO, LDAP), rôles, journal d'audit |
| Générateur de tuiles et paquets pays | Distribution centralisée des paquets hors ligne sur une flotte d'appareils, tuilage distribué à grande échelle |
| Modeleur 3D et nD | Marque blanche, versions à support long signées, support et engagement de service |

### Règles

1. Le code entreprise dépend du code communautaire, **jamais l'inverse**. Le dépôt public compile et fonctionne seul.
2. On ne retire jamais une fonctionnalité de l'édition communautaire pour la faire passer dans l'édition entreprise.
3. Les dépendances tierces sont **uniquement permissives** (`deny.toml`), pour garder la double licence possible et le noyau permissif.
4. Chaque fichier source porte un en-tête SPDX (`// SPDX-License-Identifier: …`).

### Contributions

- Un **CLA** (accord de contribution, individuel et entreprise) est obligatoire pour tout le dépôt. Il donne au titulaire le droit de redistribuer sous d'autres licences, dont la licence commerciale, et ce droit est **transférable** à la future société.
- Le texte sera établi à partir d'un modèle reconnu (Harmony Agreements / contributoragreements.org, ou l'ICLA Apache adapté), relu par un juriste, puis géré par CLA Assistant (application GitHub).
- **Tant que le CLA n'est pas en place, aucune contribution externe n'est fusionnée.**

### Titulaire des droits

- Maintenant : **« Jean-Christophe Bossia Daha and the geom contributors »**.
- Quand la société sera créée : cession des droits du mainteneur à la société, et transfert des droits du CLA. Les fichiers LICENSE et les en-têtes sont alors mis à jour.

### Marque

L'open core se protège aussi par la **marque**. Le nom de l'écosystème et de ses produits est à choisir (le nom `geom` est déjà pris sur crates.io), puis à déposer :
- auprès de l'**OAPI** (17 États d'Afrique de l'Ouest et centrale, un seul dépôt) ;
- auprès de l'**ARIPO** (Afrique anglophone et lusophone) ;
- éventuellement auprès de l'INPI ou de l'EUIPO.

Une politique de marque (`TRADEMARKS.md`) interdira aux versions dérivées d'utiliser le nom.

## Conséquences

- **Facile** : adoption du noyau par d'autres projets ; vente de licences commerciales ; protection contre la revente fermée ou en service en ligne.
- **Plus difficile** :
  - certaines administrations et entreprises évitent l'AGPL ; c'est précisément l'intérêt de la licence commerciale ;
  - le CLA freine certains contributeurs ;
  - le titulaire doit tenir à jour qui détient quels droits.
- **À vérifier en CI** :
  - `cargo deny` refuse toute dépendance copyleft ;
  - un contrôle des en-têtes SPDX sera ajouté quand le code grossira ;
  - `scripts/check-layers.py` garantit qu'aucun crate du noyau ne dépend de `apps/`.
