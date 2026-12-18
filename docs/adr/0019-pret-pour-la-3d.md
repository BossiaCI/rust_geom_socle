# ADR-0019 : Prêt pour la 3D dès le départ (règle R8)

> **Summary (EN)** — 3D is delivered at stage 7, but its foundations are laid from the start: a general perspective camera with reverse-Z and an infinite far plane, an always-on depth buffer, camera-relative coordinates (f64 on the CPU, f32 on the GPU), Z kept in data (ADR-0005) and a `TileSelector` interface that receives a view frustum. The low-level `Camera` is a look-at camera; the map camera (centre, heading, pitch, distance) is a controller built on top of it.

- **Statut** : accepté (2026-12-17), partiellement mis en œuvre dans `plat-render`
- **Concerne** : `plat-render`, `plat-tiles`, `carto`, `sig`, et la future `plat-terrain`

## Contexte

La carte 3D et le SIG 3D arrivent à l'étape 7 (M28–M32). Si le moteur 2D est conçu sans profondeur, sans perspective et avec une sélection des tuiles par rectangle, il faudra le refaire. En 3D à l'échelle de la Terre, la précision des flottants pose deux problèmes :

- les sommets tremblent quand les coordonnées absolues sont transmises au GPU en f32 ;
- l'arrière-plan et les objets lointains clignotent quand la profondeur est mal répartie.

## Options envisagées

1. **2D d'abord, 3D ajoutée plus tard** : rapide au départ, mais refonte du moteur et de la caméra à l'étape 7.
2. **Moteur 3D complet dès le départ** : retarde les applications 2D.
3. **Fondations 3D, fonctionnalités 3D plus tard** : un faible surcoût au départ.

## Décision

Option 3.

| Fondation | État |
|---|---|
| `Camera { eye, target, up, fov_y, aspect, z_near }` : matrice de vue « look-at » et projection perspective générale | **Fait** (`plat-render`) |
| Profondeur inversée (reverse-Z) et plan lointain à l'infini (`perspective_infinite_reverse`) : test `Greater`, effacement à 0 | **Fait**, et testé |
| Tampon de profondeur `Depth32Float` toujours présent | **Fait** pour la seule passe existante (cube 3D) ; à appliquer aux passes 2D quand elles seront écrites (C1) |
| Caméra cartographique (centre, cap, inclinaison, distance), qui produit `eye`, `target` et `up` ; la vue 2D est le cas « inclinaison = 0 » | C1 |
| Coordonnées relatives à la caméra : positions en f64 côté CPU, origine par tuile, envoi au GPU en f32 relatif à la caméra | C1 |
| Interface `TileSelector` qui reçoit un volume de vue (`Frustum`, J8). La première mise en œuvre accepte un rectangle | C1 |
| Z conservé dans les données (ADR-0005) | J5 et J7 |

Le tableau de `PLAN-GLOBAL.md` décrivait `Camera { position, cap, inclinaison, projection }`. La séparation ci-dessus le précise : une caméra de bas niveau générique, et un contrôleur cartographique au-dessus.

## Conséquences

- La 2D paie un tampon de profondeur, ce qui est négligeable en pratique.
- Revues d'architecture : à G0 (faite, `hello-wgpu`) et à G3a.
- Critère de sortie T2 : pas de tremblement au zoom 18 et pas de clignotement de profondeur.
