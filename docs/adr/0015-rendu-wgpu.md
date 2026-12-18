# ADR-0015 : Moteur de rendu `wgpu` et repli GL

> **Summary (EN)** — Rendering uses `wgpu` everywhere. Backend order: native default on desktop (Vulkan/Metal/DX12); on Android, Vulkan alone first, then GLES 3 alone in a separate instance (mixing both breaks EGL surface creation); on the Web, WebGPU then WebGL2. Colour output is identical on all backends: sRGB surface if available, else an sRGB view, else sRGB encoding in the shader. Validated by the hello-wgpu demo (G0).

- **Statut** : accepté (2026-12-17), validé par la démo `hello-wgpu`
- **Concerne** : `plat-render`, toutes les applications

## Contexte

Les cibles sont le desktop (Windows, macOS, Linux), le Web et Android, y compris des téléphones d'entrée de gamme dont les pilotes Vulkan sont absents ou défaillants. On veut un seul moteur, du WGSL, et des tests de rendu sans écran en CI.

## Options envisagées

1. **OpenGL ES / WebGL directement** : le plus compatible, mais une API ancienne, sans calcul GPU (compute) sur WebGL, et deux variantes de shaders.
2. **Vulkan + Metal + WebGPU à la main** : trop de travail.
3. **`wgpu`** : une seule API, WGSL, des backends Vulkan, Metal, DX12, GLES, WebGPU et WebGL2, et un rendu sans écran.

## Décision

Option 3 (`wgpu` 31). Les comportements suivants ont été mesurés avec `hello-wgpu` :

- **Ordre des backends** :
  - desktop : choix par défaut de `wgpu` ;
  - Android : **Vulkan seul**, puis **GLES seul** dans une instance séparée. Avec les deux dans la même instance, la création de la surface EGL échoue (`BadAlloc`) ;
  - Web : **WebGPU** si le navigateur l'expose, sinon **WebGL2**. Le paramètre d'URL `?backend=webgl` force le repli, pour les tests. Limite actuelle de `hello-wgpu` : le repli ne couvre que l'absence de WebGPU. Si WebGPU est détecté mais que l'adaptateur ou le device échoue, la démo s'arrête. `plat-render` devra réessayer en WebGL2 dans ce cas, avant C1.
- **Couleurs** : surface sRGB si l'adaptateur en propose une. Sinon, une vue sRGB si `SURFACE_VIEW_FORMATS` est pris en charge. Sinon (GLES, certains canvas), l'encodage sRGB est fait dans le shader (constante `override ENCODE_SRGB`). Résultat vérifié au pixel près : fond (39, 48, 69) en Vulkan comme en GLES.
- **Limites** : `Limits::downlevel_webgl2_defaults()` ajusté à la résolution de l'adaptateur, pour que le même code tourne partout.
- **Tests** : rendu sans écran, exécuté en CI sur `lavapipe` (Vulkan logiciel) avec `PLAT_RENDER_REQUIRE_GPU=1`. C'est aujourd'hui un test de fumée sur trois pixels : les deux coins opposés sont identiques, le centre en diffère, et le centre est opaque. Il ne vérifie ni la couleur exacte du fond ni l'image complète : deux coins également faux passeraient. La comparaison à des images de référence, avec tolérance, viendra avec le rendu 2D (C1-C2).

## Conséquences

- Les fonctions avancées (calcul GPU, stockage en lecture-écriture) doivent avoir un chemin de repli tant que WebGL2 et GLES sont des cibles.
- Le test « appareil réel d'entrée de gamme » (règle R7) reste à faire. Il faudra deux ou trois modèles, avant C1.
