# Visibility, session previews and viewport guides

Use **Visibility** to hide, show or invert a selection or all loaded maps. A tag search can limit a change. The editor can reveal hidden objects while selected. Focusing on selected maps dims other maps. These choices do not change what appears in the game.

**Property Actions → Game Visibility** changes game presence and converts supported parts to and from dummy entries. Those operations enter the map history. Low Detail can preview the candidates before changing their visibility. It measures loaded model bounds with the part scale and reports how many requested models have no usable geometry.

The tag field restores the last target from the project editor settings. Show and Hide record the selected
direction. Opening the panel leaves the current visibility of the objects alone.

## Nightreign

**Session Preview** filters the loaded maps by their selected variation and a random-appearance slot. It supports both the extra ten variations and previewing absent parts as ghosts. Select an attach pattern to label loaded sites. **Show Bases in Place** loads the first site of each base, applies the corresponding variation and previews its position. Reset removes placements. Duplicating a part as a variation creates a real, undoable MSB edit. Following a link from a parameter row can also select a map variation.

## Viewport

Open **Viewport Filters** to show patrol connections and detection spheres from the selected enemies' think parameters. The spheres stay pinned when the selection changes. Tile outlines in Elden Ring and Nightreign are also available on the map list. Right-click the tile icon to edit the colours. Quick view shows named fields from the first selected object. The compass uses the camera heading and the configured north offset.

In Armored Core VI, load navigation models to see flight volumes. Slicing changes the shader parameters for the separate NVVA placements. Place the plane at a height, take the current camera height, or show just the cross section.

The **Ruler** uses the rendered depth or the centre of selected objects. Move a point with the translation gizmo or type its coordinates. The tool shows length, horizontal span, signed height and XYZ offsets. Measurements are temporary and specific to one map view. Closing the view discards its input handlers, including any half-finished placement.

## Verification

- `cargo test --locked -p ed-map --lib --test scene --test param_links --test havok_banks`
- `cargo test --locked -p ed-maptools --lib --test visibility --test overlays`
- From `ui`, run `pnpm exec vitest run src/editors/maptools/overlays` and `pnpm exec playwright test map-visibility.spec.ts` after building the headless host and E2E UI.

Set `SMITHBOX_REQUIRE_GPU=1` for the renderer tests. The fixture for flight volumes includes a generated Havok cell and an AC6 archive. Retail checks are in [the maintainer list](../PROGRESS/to-verify.md).
