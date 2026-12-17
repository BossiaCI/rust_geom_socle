# ADR-0014 : Bibliothèque d'interface utilisateur

> **Summary (EN)** — Version 1 of the three applications uses `egui`/`eframe` on desktop, Web and Android. The renderer (`plat-render`) stays independent of the UI toolkit: it only needs a `wgpu` device, queue and target, so it can later be embedded in a native Kotlin/Swift shell via `uniffi`. Re-evaluated at G4.

- **Statut** : proposé (2026-12-17), à accepter avant M11 (plateforme)
- **Concerne** : `plat-ui`, `carto`, `sig`, `modeleur`

## Contexte

Il faut une interface pour le desktop (SIG, modeleur), le Web et Android (cartes), maintenue par une seule personne. La carte et la vue 3D sont dessinées par `plat-render` (`wgpu`). L'interface autour se compose de panneaux, de tableaux attributaires, de formulaires et d'arbres de couches.

## Options envisagées

1. **egui/eframe** : mode immédiat, intégration native avec `wgpu`, fonctionne sur desktop, Web et Android, licence MIT/Apache, accessibilité via AccessKit. Limites : l'apparence est moins « native », et sur mobile la saisie (clavier logiciel, gestes) est perfectible.
2. **iced** : architecture Elm, élégant, mais moins mûr sur le Web et Android.
3. **Slint** : soigné et embarquable, mais sous licence GPL ou commerciale, ce qui est incompatible avec l'ADR-0013.
4. **Interface Web (Tauri) ou natives Kotlin/Swift** : le meilleur rendu natif, mais deux ou trois piles technologiques à maintenir.

## Décision

Option 1 pour la version 1, sous deux contraintes d'architecture :

- `plat-render` ne dépend pas d'`egui`. Il reçoit un `wgpu::Device`, une `Queue` et une cible (texture ou passe de rendu). `egui` l'intègre par un rappel de rendu personnalisé (`egui-wgpu`).
- La logique applicative (`*-core`) ne dépend pas d'`egui` : l'interface n'est qu'une couche de présentation.

## Conséquences

- Une seule pile pour les trois applications et les trois plateformes.
- Une interface native mobile reste possible plus tard (moteur de rendu et logique exposés via `uniffi`), sans réécrire le moteur.
- Points à vérifier dès C1 sur un Android réel : clavier logiciel, gestes à deux doigts, densité de pixels.
- Réévaluation à G4. Si `egui` bloque le SIG (grands tableaux) ou le modeleur (manipulateurs), on écrit un nouvel ADR.
