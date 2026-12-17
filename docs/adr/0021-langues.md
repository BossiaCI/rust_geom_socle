# ADR-0021 : Langues du projet (anglais, français, portugais)

> **Summary (EN)** — Three project languages: English, French, Portuguese. Code, API docs (rustdoc), comments, commits and CHANGELOG are English only. README, user guides and application UIs are trilingual (EN source, FR and PT translations). Design documents (plans, ADRs) stay in French with an English summary, and the plans are translated to English before the `geom 0.1` release.

- **Statut** : accepté (2026-12-17)
- **Concerne** : tout le dépôt

## Contexte

Le public visé est international (écosystème Rust) et africain. Le français et le portugais sont des langues officielles de nombreux pays africains : Angola, Mozambique, Guinée-Bissau, Cap-Vert, São Tomé-et-Principe pour le portugais. Le mainteneur travaille en français.

rustdoc ne gère pas plusieurs langues. Écrire la documentation de l'API en trois langues reviendrait à tripler les commentaires et les doctests, qui sont compilés, et à les maintenir en parallèle.

## Décision

| Élément | Langue(s) | Mise en œuvre |
|---|---|---|
| Identifiants, rustdoc, commentaires, doctests | **Anglais** | Revue de code |
| Messages de commit, PR, issues, CHANGELOG, messages d'erreur des bibliothèques | **Anglais** | Modèles de PR et d'issue |
| README | **EN + FR + PT** | `README.md`, `README.fr.md`, `README.pt.md`, synchronisés à chaque PR qui les touche |
| Guides utilisateur et tutoriels (mdBook, à partir de G2) | **EN (source) + FR + PT** | `mdbook-i18n-helpers` (catalogues gettext `.po`), l'anglais sert de repli |
| Interfaces des applications | **EN + FR + PT** dès le premier écran (C1) | Fluent (`.ftl`) via `fluent-bundle` / `i18n-embed` ; aucune chaîne en dur |
| Plus tard, selon le terrain | Arabe (de droite à gauche), swahili, haoussa, amharique… | Mêmes mécanismes ; mise en forme du texte via `plat-text` |
| Documents de conception (plans, ADR) | **Français**, avec un résumé anglais en tête de chaque ADR | Plans traduits en anglais avant G2 (`geom 0.1`) |
| Glossaire de termes géométriques et SIG | **EN / FR / PT** | `docs/glossary.md`, référence pour toutes les traductions |

## Conséquences

- **Facile** :
  - un seul texte de référence pour l'API ;
  - des traductions outillées (gettext, Fluent) que des contributeurs non développeurs peuvent prendre en charge ;
  - accès direct pour l'Afrique francophone et lusophone.
- **Plus difficile** :
  - la synchronisation des README et des guides ; on vérifiera en CI les chaînes manquantes (Fluent et `.po`) quand ils existeront ;
  - le mainteneur écrit le code en anglais.
- La documentation existante du code a été traduite en anglais au moment de cette décision.
