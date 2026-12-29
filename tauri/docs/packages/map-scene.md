# Map viewport and scene tools

The commands in `crates/ed-map/src/scene` attach one viewport to each Map Editor view. The project supplies shared resources and a lease, the mounted Svelte panel releases the lease on close, and the drawing thread keeps the scene alive while it owns the viewport. Geometry may be loaded from project files or taken from open Havok documents. Removed files stay out of the scene even before save. When meshes are unavailable, a marker keeps the object selectable.

The map snapshot reuses each open map's derived object data. Selection changes can update display state without reloading its geometry. The hierarchy and gizmo use the map's existing transform actions and history. MSB group inheritance and direct draw masks are in `scene/groups.rs`. Marker categories are also used by the viewport's box-selection settings.

The **Collision layers** menu follows the game format, even before a map is loaded. Games with map collision offer Low and High. Elden Ring, Armored Core VI, Nightreign and The Duskbloods also support Fall Protection. The menu keeps at least one supported layer selected and falls back to Low when necessary. Switching games preserves preferences for unsupported layers. When opening an asset, the Model Editor prefers the first selected layer in Low, High, Fall Protection order. Assets with just Low and High use Low for Fall Protection and try the other detail level if the preferred binder is missing.

## Integration points

- `scene::stage`, `cursor` and `frame` give other tools the live camera, world-space hit and framing controls.
- **Settings → Overlay → Placement Orb** marks the point used by create, paste and transfer in the active map viewport.
- **Settings → Overlay → Active Map** shows the map ID and its current alias when one exists. This is the map shown in Map Contents, where new objects go.
  Change the distance under **Settings → Settings → Placement Orb**. The orb ignores clicks and stays out of captures that hide helpers.
- Register a `Tools` implementation with `set_tools` to consume mouse or walking input before normal viewport controls. Remove the same key to stop handling input.
- `set_overlay` replaces the named layer's geometry, markers and projected labels. Pass `Overlay::default()` to remove it.
- `set_display_groups`, `set_display_mask`, `set_draw_groups` and `set_visible` change what is shown while the document remains editable through the normal map actions.
- Applying a filter or preset in the viewport updates the existing editor settings. The region subtype filter is local to the scene.
- Changes to collision and marker colors update the visible scene in place. Each collision layer keeps its own color. A hit filter overrides those colors until disabled. Selection, draw groups and hidden layers remain in effect.
- Unsaved sculpted collision also follows the layer color. This updates the preview without reapplying the brush stroke. Painted faces and other fixed-color overlays keep their own colors.
- `scene/backdrop/source.rs` resolves the MSB flags for casting, receiving and shadow-only parts, including explicit overrides. Changing the shadow setting updates proxy, grass and prefab drawing while retaining the geometry.

In Game mode, [map lighting](map-lighting.md) resolves the light for each viewport. The
[rendering controls](renderer-rendering-tool.md) show the chosen files, settings and frame data.

## Verification

`cargo test --locked -p ed-map --test scene` covers bindings, collision inheritance, live meshes, marker and layer visibility, framing, overlays and release. Run the test with `SMITHBOX_REQUIRE_GPU=1` to require the GPU checks. `ui/e2e/map-scene.spec.ts` loads the ER page fixture in the headless application, selects and frames a map part, adjusts character and region filters and checks the live counts. `ui/src/lib/viewport/panels/tests/labels.test.ts` checks projection and coincident labels. Independent review found the removed-HKX fallback and a lease cancellation case, both addressed.

`cargo test --locked -p ed-map --lib scene::` includes the C# cases from `parity-app/Generators/MapScene.cs`. They compare draw groups, display groups, collision owners and shadow flags. See [scene dressing](map-scene-dressing.md) for grass, prefab members and Sekiro geometry. G96, G97 and G116 in [the verification list](../PROGRESS/to-verify.md) cover real scenes and lighting.
