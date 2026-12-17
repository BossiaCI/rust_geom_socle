# ADR-0022 : Hébergement du code et intégration continue

> **Summary (EN)** — The community edition is hosted in a public GitHub repository, `rust_geom_socle`, on the maintainer's account, with GitHub Actions CI. The enterprise edition will be a separate private repository. A Forgejo mirror remains possible because the workflows use the common syntax.

- **Statut** : accepté (2026-12-17)

## Décision

- Dépôt **public** `rust_geom_socle` sur le compte GitHub du mainteneur, branche par défaut `main`.
- CI : GitHub Actions (`geom-ci`, `apps-ci`), illimitée pour un dépôt public. Pas d'ancres YAML, pour rester compatible avec Forgejo Actions.
- Protection de `main` dès que la CI est verte : passage par une PR, vérifications obligatoires, pas de réécriture forcée de l'historique.
- Adresse de commit : de préférence l'adresse « noreply » de GitHub, pour ne pas exposer d'adresse personnelle dans un historique public.
- Le dépôt entreprise sera privé et séparé (ADR-0010). Il consomme le dépôt public comme dépendance git.

## Conséquences

- CI gratuite sur Linux, macOS et Windows ; projet visible dès le départ.
- Tout ce qui est poussé est public et définitif : aucun secret, aucune donnée sous licence restrictive dans le dépôt (`data/cache/` est ignoré).
