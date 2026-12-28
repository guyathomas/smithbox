# Live model viewport

Model loading preferences control map pieces, characters, assets, parts and collisions independently. A change rebuilds the affected resources in the open viewport. Bone and dummy markers remain available when the mesh is disabled.

For a Sekiro map EDGE file, the model viewport draws the matching high collision from the map's HKX archive when collision loading is enabled. The surface and points follow the selected map piece placement and then the display rotation. If the archive or entry is missing, unreadable or has no drawable shapes, the FLVER and points remain available. Map EDGE files are read-only in the Model Editor. Editable object EDGE files use the FLVER for surface snapping.

The Rendering panel shares its Status, Resolved Values and Debug visibility preferences across sections and viewports. An active lighting or surface debug selector remains visible until it is switched off.

`ed-model/src/scene` builds a viewport from the active editor view. The FLVER is the live document, so edits show up before a save. The mesh proxies, bone markers, dummies and available HKX collision share selection and visibility with the object tree. A frame can use either the entire model or the bounds of the current selection. The sidebar's camera, grid and resource tools follow the active view.

Bone and dummy labels use their respective viewport base colors, including when selected. The renderer identifies each label by kind so a bone with a numeric name keeps its bone color. Changing a marker or collision color leaves the loaded geometry, camera and animation in place.

Display rotation is a view setting kept across model changes. The controls take X, Y and Z angles in degrees, compose yaw, pitch and roll in the C# order and keep the input angles around singularities. The turntable moves on the drawing thread. A drag, adding a dummy or pulling objects into view uses the display transform of that view. Display rotation itself leaves the model and its undo history unchanged.

Rebuilds recheck the live geometry before publishing the result. The page coalesces changes that arrive during a load, including a change to a replacement document, and reopens a lost viewport. Resource and marker settings can force a rebuild. Static selections and visibility changes reuse the geometry.

In Contents, F frames the selected objects and X moves them in front of the camera. Both actions also appear in Edit and the context menu. Pull respects the view's display rotation, camera offset and gizmo origin. Moving a parent and its children together makes one undo step. The Contents options menu can refresh the viewport when live preview is off.

## Checks

- `cargo test --locked -p ed-model --lib --test scene --test edge --test model_edits` exercises the live view, quarter turns, mixed Euler angles, spinning, model switches and moving parked models between views. Sekiro fixtures check high collision bounds after placement and rotation, missing or unreadable collision, and read-only map EDGE files.
- `ui/e2e/visual-model-scene.spec.ts` opens the real SDT test model in the headless application, checks mesh counts and projected bone names, turns and frames the model, starts and resets the carousel and hides the meshes.
- The integration review identified the load invalidation, texture toggle and rotation issues. Regression checks exercise the corrected behavior. The GPU tests ran with lavapipe.

The preview tools add animated characters and composition. Batch snapshots and collision editing have their own packages.
