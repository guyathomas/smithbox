# World map and Map Information

The Map Editor's Map Information window opens from View or the world map shortcut. Elden Ring has both areas and all three tile sizes. Nightreign has six sources and a separate underground sheet, where present. Changing the filter changes which maps a click can select. The open maps are highlighted, and the selection lists the matching maps to load.

The sheet reader resolves a texture by the mask in the layout XML, preferring an exact match, then the most specific match, with the first file winning a tie. Underground images take precedence only at their own coordinates. The UI requests the visible cells by level and keeps a bounded cache. Information tiles can be edited without the background sheet installed.

Elden Ring's Map Information Editor opens the project or game mapinfotexbnd for each large tile. It can paint the map piece, map name, weather and mimicry channels. Brush paths span tile boundaries. Fill follows connected pixels of the same value. The eyedropper, palette, opacity and highlighting operate on the selected channel. A missing or invalid plane leaves the other plane usable. Pan and brush controls use the configured mouse bindings.

A stroke is one step across all affected tiles. The history holds 100 steps and stays separate from MSB edits. Save handles one tile or the modified set, and Map Save All also includes modified tiles after the panel closes. Reload asks before discarding changes, clears the paint history, and checks whether a save or another stroke intervened. Each save reads the current binder again. It preserves the order, compression and contents of unrelated files and unedited bitmaps. If an edited bitmap has changed or disappeared on disk, saving that tile fails and keeps the local paint available. A stroke made during a save remains unsaved until the next save.

## Verification

- The linked C# generator `MaptoolsWorldMap` supplies tile coordinates and original and expected binders.
- The Rust tests in `crates/ed-maptools/src/world` and `tests/world.rs` cover the grid, mask resolution, underground images, exact channel replacement, cross-tile painting, undo limits, reload and saves.
- `ui/src/editors/maptools/world/geometry.test.ts` checks pixel mapping and zoom. `ui/e2e/map-world.spec.ts` paints a project tile without a background, undoes and redoes the edit, checks disk state, saves and reloads.
- G106 in the verification list covers retail menu atlases and reading a saved project with the original editor.
