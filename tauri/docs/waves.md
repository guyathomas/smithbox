# The order of the work

First version. Three critics were still checking it, so expect corrections.

## 1. Wave 0: Formats, being ported already

Pull request: Tauri 3: map, FX and remaining file formats

- map-msb-core
- map-fmt-nav
- map-fmt-light
- map-fmt-misc
- visual-fmt-fxr3
- visual-fmt-ffxdlse
- visual-fmt-fxr1
- visual-fmt-gfx
- visual-fmt-facegen
- visual-fmt-sidecar
- script-mqb-format
- havok-fmt-misc
- map-msb-nr
- map-msb-ac6
- map-msb-sdt-ds3
- map-msb-bb-des-ds1
- map-msb-ds2
- map-msb-dbnt

## 2. Wave 1: Foundation and Param Editor

Pull request: Tauri 3: foundation, app shell and Param Editor

- arch-scaffold
- core-vfs
- core-settings
- core-ui-kit
- core-project-model
- core-save-undo
- param-assets
- core-app-host
- core-props
- param-bank
- core-shell-ui
- param-edit-core
- core-project-ui
- param-search-engine
- param-ui-shell-lists
- param-ui-fields

## 3. Wave 2: Engines, services and renderer core

Pull request: Tauri 3: engines, shared services and renderer core

- visual-texture-codec
- visual-fx-model
- visual-fbx
- script-esd-dlse-edd
- script-lua50-compiler
- script-luadec-core
- script-sound-formats
- havok-anim-codec
- havok-geometry-read
- maptools-recast
- core-code-editor
- core-reference-helpers
- core-preferences-ui
- core-metadata-ui
- core-game-link
- core-game-read-formats
- core-mcp-host
- script-text-core
- renderer-gpu-core
- renderer-math-camera
- renderer-locators
- renderer-material-definitions
- visual-fx-runtime
- script-luadec-passes
- havok-geometry-build
- core-game-read-havok
- renderer-presenter
- renderer-undo-selection
- renderer-textures
- renderer-scene-core
- renderer-animation-data
- script-luadec-hks
- script-lua-lang
- maptools-nav-model
- maptools-collision-geometry
- renderer-resources
- renderer-scene-pipeline
- maptools-nav-rules
- maptools-nav-nvm
- maptools-nav-ngp
- maptools-nav-generate

## 4. Wave 3: Editor backends, param tools and the first viewport

Pull request: Tauri 3: editor backends, param tools and first viewport

- param-references
- param-mass-edit-engine
- param-ui-tables
- param-finders-compare
- param-data-transfer
- param-delta-patcher
- param-upgrader
- param-ac-assembly
- param-reloader
- core-composition
- script-emevd-core
- script-esd-core
- script-tae-data
- script-gparam-core
- script-cutscene-core
- script-sound-backend
- script-lua-sim
- visual-material-core
- visual-texture-core
- visual-fx-core
- visual-model-core
- visual-facegen-core
- visual-projectile-sim
- havok-doc-model
- havok-bhv-backend
- havok-anim-clip
- map-meta
- renderer-flver-geometry
- renderer-flver-materials
- renderer-shaders-basic
- renderer-lighting
- param-ui-mass-edit
- param-weapon-generator
- script-tae-edit
- visual-fx-edits
- visual-model-edits
- havok-bank
- havok-anim-session
- map-session
- renderer-mesh-proxies
- renderer-shaders-flver-base
- havok-behavior-core
- map-ds2-generators
- map-placement-rules
- map-actions
- havok-break-data
- maptools-collision-world
- map-companion-banks
- map-havok-banks
- renderer-debug-primitives
- havok-behavior-ops
- map-check-search
- renderer-gizmos-grids
- renderer-viewport-host
- renderer-viewport-ui

## 5. Wave 4: Editor interfaces and the rest of the renderer

Pull request: Tauri 3: editor interfaces and full renderer

- core-file-browser
- core-event-flags
- script-text-ui
- script-text-merge
- script-emevd-ui
- script-tae-ui-lists
- script-lua-editor
- script-gparam-ui
- script-sound-ui
- visual-material-ui
- visual-texture-ui
- visual-texture-layout
- visual-model-ui-lists
- visual-fx-ui-list
- visual-fx-ui-tree
- visual-facegen-ui
- havok-editor-ui
- havok-bhv-ui
- havok-anim-editor-ui
- map-shell-ui
- param-row-name-generator
- renderer-animation
- renderer-collision-navmesh
- renderer-shadows-depth
- renderer-post-tonemap
- renderer-fx
- renderer-shaders-flver-surfaces
- renderer-preview-capture
- script-text-tools
- script-emevd-code-tools
- script-esd-ui
- script-tae-ui-timeline
- script-tae-massedit-ui
- script-gparam-search-massedit
- script-gparam-transfer
- visual-texture-gfx-ui
- visual-model-ui-props
- visual-model-check-diff
- visual-model-search-massedit
- visual-model-transfer-export
- havok-properties-ui
- havok-behavior-views-ui
- havok-behavior-tools
- havok-anim-tools-ui
- havok-anim-fbx
- map-list-ui
- map-content-ui
- map-properties-ui
- map-data-ui
- maptools-query-massedit
- maptools-create-prefab
- maptools-list-files
- maptools-obj-export
- maptools-display-groups
- param-map-links
- renderer-post-screenspace
- renderer-fog
- renderer-icons
- script-esd-code
- script-cutscene-ui
- havok-behavior-actions-ui
- havok-behavior-scripts
- havok-anim-timeline-ui
- maptools-actions-selection
- maptools-asset-transfer
- maptools-world-map
- havok-node-graph

## 6. Wave 5: Everything with a viewport, map and model tools

Pull request: Tauri 3: viewport editors, map and model tools

- map-scene
- visual-model-scene
- visual-fx-viewport
- visual-facegen-viewport
- script-tae-playback
- havok-behavior-viewer
- havok-anim-viewport
- core-preview-tools
- map-lighting
- visual-projectile-ui
- script-tae-effects-combo
- script-cutscene-viewport
- maptools-transform
- maptools-visibility-overlays
- maptools-nav-ui-view
- maptools-collision-ui
- maptools-edge-walls
- maptools-forbidden-regions
- maptools-first-person-ui
- maptools-asset-variant
- visual-model-collision
- visual-model-snapshots
- renderer-rendering-tool
- script-gparam-viewport
- script-lua-viewport
- maptools-nav-ui-edit
- maptools-collision-create
- maptools-live-preview
- maptools-browsers-validation
- visual-model-edge-grass
- visual-model-preview-tools
- maptools-nav-ui-nvm
- maptools-nav-ui-ngp
- maptools-light-shell

## 7. Wave 6: Merges, running game, servers, game ports, release

Pull request: Tauri 3: merges, reloaders, servers, game ports and release

- param-merge
- script-emevd-merge
- script-esd-merge
- script-tae-merge
- script-gparam-merge
- visual-fx-merge
- visual-material-merge
- havok-behavior-merge
- maptools-port-core
- visual-character-scale
- script-text-reloader
- script-gparam-reloader
- visual-material-reloader
- visual-fx-reloader
- visual-scaleform-reloader
- core-mcp-tools-data
- core-mcp-tools-scripts
- core-mcp-tools-scene
- core-soapstone
- core-updater-release
- havok-dev-tools
- renderer-native-surface
- param-merge-full-mod
- maptools-port-ds3
- maptools-port-ernr

## Risks

- Tauri 3 is an alpha. It is pinned and used by one crate only, but an alpha update can still break the host.
- Frame delivery was measured only on WebKitGTK under Xvfb without a GPU, in a debug build with dummy frames. WebView2 and real GPUs are unmeasured, so the viewport depends on the gate in wave 2.
- No game files are available here. Whole-file parity and the look of the viewport depend on the user's machine and checklists.
- sb-fields is not merged yet. The property contract was tried against its working copy, and no provider has been written.
- The text field was tested in Chromium only, and pointer lock was only seen to exist in WebKitGTK. Neither was tried in WebView2.
- The wave order was checked by script against dependencies I encoded by hand from the maps, so a dependency missing there would not be caught.
- Waves 3, 4 and 5 hold 55, 67 and 34 packages, which is large for one pull request each. Splitting them by editor would work but changes the one-pull-request-per-milestone rule, so the user should decide.
- Both programs can write the same settings files at once. Re-reading before writing narrows the race but doesn't remove it.
- BC texture encoding can't match the C# encoder byte for byte, and Oodle needs the game's DLL.
- HKS scripts can be decompiled but not compiled, so their test fixtures need sample files.
- /Claude is git-ignored, so architecture.md and the maps are not in any commit. Agents in other worktrees must be given them explicitly.
