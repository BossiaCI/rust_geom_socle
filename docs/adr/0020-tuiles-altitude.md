# ADR-0020 : Format des tuiles d'altitude

> **Summary (EN)** — Terrain is shipped as quantized height grids (257 × 257 samples per tile, shared borders) compressed losslessly in a dedicated PMTiles archive; meshes are built on the device with RTIN at a screen-space error tolerance. Quantization step and compression codec are settled by measurement at T1.

- **Statut** : proposé (2026-12-17), à réexaminer et accepter à T1 (M28)
- **Concerne** : `tiler --dem`, `plat-terrain`, paquets hors ligne (ADR-0017)

## Contexte

La 3D géospatiale drape les cartes sur un relief, à partir du MNT Copernicus GLO-30. Les paquets hors ligne doivent rester petits (mobiles africains, données chères). Le maillage doit s'adapter à l'erreur en espace écran, sans fissures entre les tuiles.

## Options envisagées

1. **Maillages pré-calculés** (quantized-mesh, à la manière de Cesium) : peu de calcul sur l'appareil, mais des maillages figés à une tolérance donnée, et une taille plus grande que la grille compressée.
2. **Raster encodé en image** (Terrain-RGB ou Terrarium, PNG ou WebP) : très répandu et décodable partout, mais la compression des images n'est pas optimale pour les altitudes.
3. **Grille quantifiée, compression sans perte choisie sur mesure** : la plus compacte, maillée sur l'appareil.

## Décision

Option 3, à confirmer à T1.

- Tuiles de **257 × 257** échantillons : 2ᵏ + 1, comme l'exige RTIN, avec des bords partagés entre tuiles voisines.
- Quantification en entiers. Le pas sera fixé à T1 ; proposition : 0,1 m, comme Terrain-RGB, ce qui est très inférieur à la précision du MNT.
- Compression sans perte (prédiction par différences puis codeur entropique). À T1, on la compare à un Terrarium en WebP sans perte, et on retient le plus petit, à vitesse de décodage acceptable.
- Stockage dans un **PMTiles dédié**, intégré au paquet hors ligne (ADR-0017).
- Maillage construit sur l'appareil par **RTIN**, avec une tolérance d'erreur en mètres déduite de l'erreur en espace écran, et des bordures verticales (jupes) contre les fissures.

## Conséquences

- Le niveau de détail est ajusté sur l'appareil, sans retraiter les données.
- Le coût CPU du maillage est à mesurer sur un Android d'entrée de gamme (critère T1).
- Si l'option 2 donne des paquets comparables, on la retient pour sa compatibilité. Cette décision sera consignée en remplaçant cet ADR.
