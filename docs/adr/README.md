# Architecture Decision Records (ADR)

> **Summary (EN)** — Index of the project's architecture decisions. ADRs are written in French with an English summary at the top (ADR-0021). New ADRs copy [`0000-modele.md`](0000-modele.md) and take the next free number; an accepted ADR is never rewritten, it is superseded by a new one.

| N° | Titre | Statut | À accepter avant |
|---|---|---|---|
| [0001](0001-toolchain-et-msrv.md) | Toolchain, MSRV et édition | accepté | — |
| [0002](0002-hierarchie-numerique.md) | Hiérarchie numérique et prédicats exacts | proposé | J1 |
| [0003](0003-dimension.md) | Dimension statique et dynamique, transformations | proposé | J2 |
| [0004](0004-no-std.md) | `no_std` dès le départ | accepté | — |
| [0005](0005-coordonnees-sig.md) | Coordonnées SIG (Z et M) | proposé | J5 |
| [0006](0006-tolerances.md) | Gestion des tolérances | proposé | J1 |
| [0007](0007-booleens-2d.md) | Opérations booléennes 2D | proposé | J6 |
| [0008](0008-polymorphisme.md) | Polymorphisme des géométries | proposé | J3 |
| [0009](0009-erreurs.md) | Gestion des erreurs | proposé | J1 |
| [0010](0010-licences-et-editions.md) | Licences, éditions, titulaire des droits | accepté | — |
| [0011](0011-interoperabilite.md) | Interopérabilité avec l'écosystème | proposé | J5 |
| [0012](0012-bornes-generiques.md) | Bornes génériques | proposé | J1 |
| [0013](0013-reutilisation-ou-ecriture.md) | Écrire à la main ou réutiliser | accepté | — |
| [0014](0014-interface-utilisateur.md) | Bibliothèque d'interface utilisateur | proposé | M11 |
| [0015](0015-rendu-wgpu.md) | Rendu `wgpu` et repli GL | accepté | — |
| [0016](0016-styles-cartographiques.md) | Modèle de style cartographique | proposé | M12 |
| [0017](0017-paquets-hors-ligne.md) | Paquets hors ligne | proposé | C3 |
| [0018](0018-document-du-modeleur.md) | Document du modeleur | proposé | M32 |
| [0019](0019-pret-pour-la-3d.md) | Prêt pour la 3D (R8) | accepté | — |
| [0020](0020-tuiles-altitude.md) | Tuiles d'altitude | proposé | T1 |
| [0021](0021-langues.md) | Langues du projet | accepté | — |
| [0022](0022-hebergement.md) | Hébergement et CI | accepté | — |

Statuts :

- **accepté** : la décision est en vigueur, et le plus souvent déjà appliquée dans le code ou la CI ;
- **proposé** : la décision est rédigée et sert de référence, mais le mainteneur doit l'accepter au plus tard au jalon indiqué. Le critère de sortie de J0 (`PLAN.md`, §4) exige que les ADR soient rédigés ; leur acceptation suit cet échéancier, et une revue d'ADR a lieu au début de chaque jalon concerné.

Un ADR proposé peut encore changer sans nouvel ADR. Un ADR accepté ne change plus : on le remplace par un nouvel ADR.
