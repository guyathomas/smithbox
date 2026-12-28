# Additional checks with real game files

Start with [G1 to G4 and the Oodle checks](to-verify.md). Use project copies and keep the originals for comparison.

| # | What to try | Editor or package |
|---|---|---|
| G100 | In a game project, compare conditional references, community names, entity ID warnings, custom table columns and multi-row edits to the C# Map Editor. Close without saving and check the original MSB, then save a second edit and reopen it in both editors. | map-properties-ui, map-data-ui |
| G101 | Make a randomized edit to an open and a closed test map. Check that the preview agrees with both results, undo affects the open map, and the closed map has a backup when enabled. Check that a replaced object is skipped. | maptools-query-massedit |
| G102 | Compare selection groups, camera framing, rotated grids and AC6 name assignment on a copy of a map. Try a DS3 ceremony and a collision reference in both directions. | maptools-actions-selection |
| G103 | Edit and restore a Load List, check ENFL owner links, then generate a token list and thread info for an AC6 map with dummy enemies. Open the saved files in the C# editor and check slots and ordering. | maptools-list-files |
| G104 | Select a map parent and some of its children. Export with and without reflection and centering, open the OBJ in a 3D package and check winding, alpha, UVs, normal and specular maps. | maptools-obj-export |
| G105 | Transfer a pair of parts sharing a map piece to a second area. Confirm the model, textures and low-detail companion in the C# editor. Check undo, and check that editing a binder after the save prompt prevents the write. | maptools-asset-transfer |
| G106 | Check Elden Ring and Nightreign sheet masks, zoom, underground replacement and loading under the cursor. In Elden Ring paint all four channels across the edge of a large tile and reopen the save in the C# editor. | maptools-world-map |
| G107 | In both map and model tools, fork an asset with shared textures, shift one material and compare the saved mesh and textures in the other editor. Check that unrelated instances keep their old appearance. | maptools-asset-variant |
| G108 | In a populated map, walk over slopes, stairs, low ceilings and the boundary between cells. Compare the material readout, motion and camera height. Switch views while paused and check input focus on return. | maptools-collision-world, maptools-first-person-ui |
| G109 | In Elden Ring, select and resize rotated save and multiplayer restrictions. Save, reload, undo and check the affected region with the original editor. | maptools-forbidden-regions |
| G110 | On a copied map with shared collision references, preview a named layer, paint an inherited mask and undo. Compare automatic assignment on a dense group of overlapping cells before saving. | maptools-display-groups |
| G111 | In a Sekiro project copy, open the EDGE and WALL tools. Draw, split, repair and undo a ledge. Paint walls across adjacent high and low collision models and reopen both files in each editor. | Sekiro ledges and walls |
| G113 | In a project copy, preview collision layers and materials, brush over a body boundary, then create collision from a model and a drawn outline. Reopen the binder and check movement and fall protection. | Collision editing |
| G116 | Compare daylight, fog, shadows, SSAO, GPARAM and BTL transitions with the reference editor. Check grass, Sekiro edges, prefab assets and a particle effect with deferred lights on a desktop GPU. | Lighting and rendering |
| G117 | In a rotated map, pull a group to the camera, snap high and low pieces separately and together and assign collisions. Check offsets, arrows, saved references and undo against the original editor. | Transform tools |
| G119 | Inspect patrol routes and detection radii for an enemy, measure a distance between maps and close one of two views while placing a point. Compare a Nightreign variation and a random appearance slot against the reference. | Visibility and overlays |
| G122 | Compare an animated character and a placed light, a message, SFX, wind and an asset dummy effect in two views. Move the camera while paused and compare the light falloff. | Live preview |
| G124 | Switch a referenced part and verify the linked names after reopening the map. Port a piece from another map with textures, inspect the two-way connections and try World Reloader on a supported installation. | Map and model browsers |
| G127 | Open a copy of a Duskbloods project where the old editor saved only gameparam_nt.parambnd.dcx. Check the warning, verify the rows, save and reopen. The old file should remain unchanged and the full game binder should take priority. | Param bank |
| G135 | Save two maps that have edited selection groups. Reopen both after Save All, then repeat with the second group file write blocked. Check the successful groups survive and the failed map stays dirty until retried. | Map selection |
| G136 | Leave an unrelated Texture Editor edit pending. Preview a part or texture transfer, cancel once, then change the edited texture before confirming. Verify that stale approval writes no textures and that the next prompt names the current binders. | [Transfers](../packages/maptools-asset-transfer.md) |
| G137 | Rename an object, edit another object's community name and discard the pending rename. Reopen the map and verify that the direct edit and original object's name both remain. | Map aliases |
| G138 | Choose an explicit target map, review the destination models, and change a source part before applying. Check that no new model or map edit was published. Repeat with the current map as target. | [Transfers](../packages/maptools-asset-transfer.md) |
| G139 | Select a region and a part with editable names. Compare the rename preview with the fields in each map. Copy a position, paste it onto two parts, undo, and check the value after restarting. | [Map Properties](../packages/map-properties-ui.md) |
| G140 | Open two cameras in one map view and a third in a different view. Frame the selection from Properties. Hide regions by type, then show them in Map Contents. Check which cameras move and which maps change visibility. | Map viewports |
| G141 | Open a second map view. Use a linked region to load another map, then follow the region again. Check that the destination is selected in the chosen view. | Map connections |
| G142 | Switch objects with a property menu open. Check that it closes and that a saved transform applies only to the object whose properties have loaded. | Map Properties |
