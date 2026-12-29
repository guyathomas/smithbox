# Sekiro ledges and walls

Select a collision in a loaded map. The Edges tool edits the collision model's EDGE companion. All placements of the model share the file. Grapples, hang chains and hug chains use collision-local positions. Enter coordinates in the tool or place points in the viewport. Surface placement uses high collision when it is loaded, with low collision as the fallback. Object EDGE files are read-only.

Choose an entry to frame, change its fields, duplicate or remove it. Select an endpoint to move the connected segments together. Splitting a segment preserves the chain. The issues list offers individual repairs and Fix All. A changed collision, file or map cancels a gesture that was based on its previous state.

Walls uses the triangle keys from low collision. Mark a wall, explicitly mark a non-wall or clear a mark to let the game choose. Blocking a jump changes NOJUMPWALL independently. Releasing a stroke records one map history step across all the touched placements. Undo, redo and save use the same companion banks as the regular map editor.

The wall cursor uses `Viewport_Wall_Hover_Color` and `Viewport_Wall_Alpha`. It sits 0.05 units above the collision face in local space, clear of the wall and no-jump fills.

## Checks

- `parity-app/Generators/MaptoolsEdge.cs` exercises the C# geometry and editing functions. `cargo test --locked -p sb-mapfiles --lib edge_edit` compares 18 encoded states and 80 ray tests and checks malformed indices.
- `cargo test --locked -p ed-maptools --test ledges` exercises chain edits, shared endpoints, grapple repairs, undo and saving the paired binder.
- `ui/e2e/map-ledges.spec.ts` creates a file, splits a ledge, moves its endpoint, repairs duplicates, undoes the repair and enters and exits wall painting.
- Check high and low collision alignment and painting across a pair of retail collision models in G111.
