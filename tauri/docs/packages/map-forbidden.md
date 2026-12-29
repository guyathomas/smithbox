# Forbidden Regions

The Elden Ring Map Editor shows Save Limit and Multiplay Limit boxes from each loaded map's MFR file. Choose a map in Forbidden Regions to create a file or edit an existing one. You can add a four-metre box in front of the camera, put one on a picked surface or fit one around selected map objects. Editing positions uses the same local axes as the MSB even when the map is displayed at an offset.

Filter or select boxes in the list, frame them, edit centre, full size and rotation, duplicate them or remove them. In viewport editing mode, hovering and selecting use the oriented box. The transform handles preview the edit while you drag. Releasing them records the change once. A changed map, selection or file invalidates an unfinished edit. A mirrored box keeps its handedness through ordinary rotations. Reset Rotation restores the standard axes.

The grid warning counts boxes that extend beyond the file's coverage. Fit Grid includes their rotated footprints. MFR changes use Map Editor history, saving and conflict handling. A newly created file uses Kraken compression when saved, so the game's compression library must be available.

## Checks

The fixtures from `parity-app/Generators/MaptoolsForbiddenRegion.cs` compare box geometry, quaternions, rays and mirrored orientations with C#. Run `cargo test --locked -p ed-maptools --lib forbidden` and `cargo test --locked -p ed-maptools --test forbidden` for these checks, grid fitting and edits through the command registry. The browser exercise in `ui/e2e/map-walk.spec.ts` creates and edits a file after leaving First Person.

With a retail project, check placement in two adjacent world tiles, drag a mirrored box in local and world mode, undo, save and compare each map's MFR in the C# editor.
