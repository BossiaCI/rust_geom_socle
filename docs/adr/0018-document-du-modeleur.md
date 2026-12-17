# ADR-0018 : Format du document du modeleur

> **Summary (EN)** — The modeller's native document is versioned RON (via `serde`), with a chain of tested migrations `vN → vN+1`. Large binary payloads may move to side buffers referenced by hash if measurements require it. Interchange is by export: glTF 2.0, OBJ and STL (import later).

- **Statut** : proposé (2026-12-17), à accepter avant M32 (modeleur)
- **Concerne** : `modeleur-core`, `geom-io`

## Contexte

Le document du modeleur contient une scène, des objets, des matériaux simples et une pile de modificateurs non destructifs. Il doit :

- survivre aux évolutions du logiciel (les anciens fichiers restent ouvrables) ;
- rester lisible et comparable (diff) pendant le développement ;
- s'exporter vers les outils standard.

## Options envisagées

1. **glTF comme format natif** : universel, mais il ne représente ni les modificateurs ni l'historique ; le format natif perdrait de l'information.
2. **Binaire (`bincode`, `postcard`)** : compact et rapide, mais opaque, et les migrations sont fragiles.
3. **JSON** : lisible, mais verbeux, et sans représentation directe des enums Rust.
4. **RON** : lisible, compact pour du texte, représente naturellement les types Rust via `serde`.

## Décision

Option 4.

- Le fichier commence par `version: N`. Au chargement, les migrations `vN → vN+1` s'appliquent en chaîne jusqu'à la version courante. Chaque migration est testée par un fichier exemple conservé dans `tests/fixtures/`.
- On n'écrit que la version courante : pas de sauvegarde dans un ancien format.
- Si les maillages font grossir le document au-delà de quelques Mo (mesure faite au prototype M32), on les sort dans des tampons binaires annexes référencés par leur `sha256`. Cela fera l'objet d'un nouvel ADR.
- Exports : glTF 2.0 (format principal), OBJ et STL, par `geom-io`. Import glTF et OBJ dans un second temps.

## Conséquences

- On peut faire des diffs et réparer un document à la main.
- La stabilité du format devient une contrainte : un champ renommé exige une migration.
