# The order of the work

Made from [packages.tsv](packages.tsv), which also has the crate and the dependencies of each package. A package starts when
what it depends on is there; the waves only say which pull request it goes into (architecture.md §13). Lines inside a wave are
the areas, in no order.

After changing `packages.tsv`, run `sh tauri/ci/check-packages.sh` and correct this file.

## 1. Wave 0: Map, FX and remaining file formats (12)

Milestone 4. The map format for Elden Ring is in it; the other games follow in 0b.

- **map** (4): map-msb-core, map-fmt-nav, map-fmt-light, map-fmt-misc
- **visual** (6): visual-fmt-fxr3, visual-fmt-ffxdlse, visual-fmt-fxr1, visual-fmt-gfx, visual-fmt-facegen, visual-fmt-sidecar
- **script** (1): script-mqb-format
- **havok** (1): havok-fmt-misc

## 2. Wave 0b: Map formats of the other games (6)

Runs beside wave 1. Needs only `map-msb-core`.

- **map** (6): map-msb-nr, map-msb-ac6, map-msb-sdt-ds3, map-msb-bb-des-ds1, map-msb-ds2, map-msb-dbnt

## 3. Wave 1: Foundation, app shell and Param Editor (16)

The first version that runs. Specified in [wave-1.md](wave-1.md).

- **arch** (1): arch-scaffold
- **core** (9): core-vfs, core-settings, core-ui-kit, core-project-model, core-save-undo, core-app-host, core-props, core-shell-ui, core-project-ui
- **param** (6): param-assets, param-bank, param-edit-core, param-search-engine, param-ui-shell-lists, param-ui-fields

## 4. Wave 2: Engines, shared services and renderer core (42)

Ends with the measurement of the viewport (`renderer-presenter`). What needs no app can start at once.

- **visual** (4): visual-texture-codec, visual-fx-model, visual-fx-runtime, visual-fbx
- **script** (8): script-esd-dlse-edd, script-lua50-compiler, script-luadec-core, script-luadec-passes, script-luadec-hks, script-lua-lang, script-sound-formats, script-text-core
- **havok** (3): havok-anim-codec, havok-geometry-read, havok-geometry-build
- **maptools** (7): maptools-recast, maptools-nav-model, maptools-nav-rules, maptools-nav-nvm, maptools-nav-ngp, maptools-nav-generate, maptools-collision-geometry
- **core** (9): core-code-editor, core-timeline, core-reference-helpers, core-preferences-ui, core-metadata-ui, core-game-link, core-game-read-formats, core-game-read-havok, core-mcp-host
- **renderer** (11): renderer-gpu-core, renderer-presenter, renderer-math-camera, renderer-undo-selection, renderer-locators, renderer-material-definitions, renderer-animation-data, renderer-textures, renderer-scene-core, renderer-scene-pipeline, renderer-resources

## 5. Wave 3: Editor backends, param tools and the first viewport (59)

- **param** (11): param-references, param-mass-edit-engine, param-ui-mass-edit, param-ui-tables, param-finders-compare, param-data-transfer, param-delta-patcher, param-upgrader, param-weapon-generator, param-ac-assembly, param-reloader
- **core** (1): core-composition
- **map** (11): map-read, map-meta, map-query-core, map-session, map-entities, map-actions, map-ds2-generators, map-placement-rules, map-check-search, map-havok-banks, map-companion-banks
- **script** (8): script-emevd-core, script-esd-core, script-tae-data, script-tae-edit, script-gparam-core, script-cutscene-core, script-sound-backend, script-lua-sim
- **visual** (8): visual-material-core, visual-texture-core, visual-fx-core, visual-fx-edits, visual-model-core, visual-model-edits, visual-facegen-core, visual-projectile-sim
- **havok** (9): havok-doc-model, havok-bank, havok-bhv-backend, havok-behavior-core, havok-behavior-ops, havok-anim-clip, havok-pose-layers, havok-anim-session, havok-break-data
- **maptools** (1): maptools-collision-world
- **renderer** (10): renderer-flver-materials, renderer-flver-geometry, renderer-shaders-basic, renderer-shaders-flver-base, renderer-lighting, renderer-mesh-proxies, renderer-debug-primitives, renderer-gizmos-grids, renderer-viewport-host, renderer-viewport-ui

## 6. Wave 4: Editor interfaces and the rest of the renderer (66)

- **core** (3): core-file-browser, core-event-flags, core-preview-tools
- **script** (16): script-text-ui, script-text-tools, script-text-merge, script-emevd-ui, script-emevd-code-tools, script-esd-ui, script-esd-code, script-tae-ui-lists, script-tae-ui-timeline, script-tae-massedit-ui, script-lua-editor, script-gparam-ui, script-gparam-search-massedit, script-gparam-transfer, script-sound-ui, script-cutscene-ui
- **visual** (12): visual-material-ui, visual-texture-ui, visual-texture-layout, visual-texture-gfx-ui, visual-model-ui-lists, visual-model-ui-props, visual-model-check-diff, visual-model-search-massedit, visual-model-transfer-export, visual-fx-ui-list, visual-fx-ui-tree, visual-facegen-ui
- **renderer** (10): renderer-icons, renderer-animation, renderer-collision-navmesh, renderer-shadows-depth, renderer-post-tonemap, renderer-post-screenspace, renderer-fog, renderer-fx, renderer-shaders-flver-surfaces, renderer-preview-capture
- **havok** (12): havok-editor-ui, havok-properties-ui, havok-bhv-ui, havok-behavior-views-ui, havok-behavior-actions-ui, havok-behavior-scripts, havok-behavior-tools, havok-node-graph, havok-anim-editor-ui, havok-anim-timeline-ui, havok-anim-tools-ui, havok-anim-fbx
- **map** (5): map-shell-ui, map-list-ui, map-content-ui, map-properties-ui, map-data-ui
- **param** (2): param-map-links, param-row-name-generator
- **maptools** (6): maptools-query-massedit, maptools-actions-selection, maptools-list-files, maptools-obj-export, maptools-asset-transfer, maptools-world-map

## 7. Wave 5: Everything with a viewport, map and model tools (36)

- **map** (3): map-scene, map-scene-dressing, map-lighting
- **renderer** (1): renderer-rendering-tool
- **script** (5): script-gparam-viewport, script-tae-playback, script-tae-effects-combo, script-cutscene-viewport, script-lua-viewport
- **visual** (8): visual-model-scene, visual-model-collision, visual-model-snapshots, visual-model-edge-grass, visual-model-preview-tools, visual-fx-viewport, visual-facegen-viewport, visual-projectile-ui
- **havok** (2): havok-behavior-viewer, havok-anim-viewport
- **maptools** (17): maptools-create-prefab, maptools-display-groups, maptools-transform, maptools-visibility-overlays, maptools-nav-ui-view, maptools-nav-ui-edit, maptools-nav-ui-nvm, maptools-nav-ui-ngp, maptools-collision-ui, maptools-collision-create, maptools-light-shell, maptools-edge-walls, maptools-forbidden-regions, maptools-first-person-ui, maptools-asset-variant, maptools-live-preview, maptools-browsers-validation

## 8. Wave 6: Merges, running game, servers, game ports, release (25)

- **param** (2): param-merge, param-merge-full-mod
- **script** (6): script-emevd-merge, script-esd-merge, script-tae-merge, script-gparam-merge, script-text-reloader, script-gparam-reloader
- **visual** (6): visual-fx-merge, visual-material-merge, visual-character-scale, visual-material-reloader, visual-fx-reloader, visual-scaleform-reloader
- **havok** (2): havok-behavior-merge, havok-dev-tools
- **maptools** (3): maptools-port-core, maptools-port-ds3, maptools-port-ernr
- **core** (5): core-mcp-tools-data, core-mcp-tools-scripts, core-mcp-tools-scene, core-soapstone, core-updater-release
- **renderer** (1): renderer-native-surface

## The size of waves 3 to 5

They hold 59, 66 and 36 packages. One pull request each is too much to review, and would keep finished editors off main for a
long time. The areas above are independent enough to be pull requests of their own: each would be a milestone, so there is still
one pull request per milestone. **The maintainer hasn't decided this yet.** Until then it stays one per wave. Wave 1 and 2 aren't affected.
