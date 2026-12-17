# ADR-0017 : Format des paquets hors ligne

> **Summary (EN)** — An offline package is a set of files described by a `manifest.toml`: PMTiles v3 archives (vector tiles in MVT, raster, terrain per ADR-0020), a search index, and metadata. The manifest lists every file with its size and SHA-256 and is signed with Ed25519; the applications embed the publisher public keys. Version 1 updates replace whole files; deltas come later.

- **Statut** : proposé (2026-12-17), à accepter avant C3
- **Concerne** : `tiler`, `plat-tiles`, `carto`, `sig`

## Contexte

Les utilisateurs visés ont une connexion rare ou chère : on télécharge un pays une fois, en Wi-Fi, puis on l'utilise hors ligne. Il faut :

- un format lisible par plage HTTP et en local ;
- un seul fichier par jeu de tuiles (les systèmes de fichiers mobiles supportent mal des millions de petits fichiers) ;
- un contrôle d'intégrité, et une garantie d'origine (paquets partagés de téléphone à téléphone).

## Options envisagées

1. **Répertoire `z/x/y`** : simple, mais des millions de fichiers, et des copies lentes.
2. **MBTiles (SQLite)** : répandu, mais SQLite est nécessaire même pour lire une tuile, et l'accès direct par HTTP est impossible.
3. **PMTiles v3** : un seul fichier, un répertoire compact indexé par identifiants de Hilbert, une lecture par plage HTTP, et une spécification ouverte et simple.

## Décision

Option 3, avec un manifeste signé.

- Contenu d'un paquet :
  - un ou plusieurs `*.pmtiles` (vecteur MVT, raster WebP ou PNG, relief selon l'ADR-0020) ;
  - un index de recherche (format défini en C3) ;
  - un `manifest.toml`.
- `manifest.toml` : version du format, identifiant du paquet, emprise, zooms, licence et attribution des données (OSM : ODbL), puis, pour chaque fichier, son chemin, sa taille et son `sha256`.
- Signature : un fichier `manifest.toml.sig` en **Ed25519** (crate `ed25519-dalek`, licence BSD-3). Les clés publiques de l'éditeur sont intégrées à l'application. Un paquet non signé n'est accepté qu'en mode développeur.
- Mise à jour en version 1 : on remplace les fichiers dont le `sha256` a changé. Les mises à jour différentielles seront étudiées plus tard.

## Conséquences

- Les paquets peuvent être partagés de pair à pair (Bluetooth, carte SD) sans perte de confiance.
- Les clés doivent être gérées : rotation, révocation par une liste dans l'application, et sauvegarde hors ligne de la clé privée, jamais dans le dépôt.
