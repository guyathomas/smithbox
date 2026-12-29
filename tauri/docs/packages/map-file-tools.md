# Map file tools and extraction

## List files

The four tools in the Map Editor's Data section use the files found by the project locator. The file chooser distinguishes paths with the same short name. The editor keeps one document per path. Changing a list through one view invalidates an older page of rows in another. Save All includes these documents. Revert goes back to the saved snapshot.

* **Load Lists** reads Shift-JIS. Structured edits preserve untouched lines, comments, line endings and padding. Enable or disable an entry, insert or move rows, and switch to raw text to edit the whole file. The raw editor keeps the revision at which the text was read.
* **Entry File Lists** keeps the full 64-bit values with their strings. The owner depends on the game's numbering scheme. A list can link to a loaded object or invasion point. The import distinguishes a file from the game from a path for which an empty value needs approval.
* **Parts Token ID Lists** in AC6 preserves repeated IDs. Adding a loaded map fills its list. Regeneration takes enemies followed by dummy enemies and skips ID −1. Rows show the matching enemy, expected ID and PartsTokenParam name when available.
* **AI Thread Info** in AC6 counts ordinary enemies. Generation requires each listed map to be open. It retains the block index and assigns the three slots over cycles of 5, 6 and 12. The game file cannot represent an empty map with no assignments.

The code is in `ed-maptools/src/lists` and `ui/src/editors/maptools/lists`. The C# references under Map Editor/Tools are Load List, EntryFileListTool, Parts Token ID List and AI Thread Info.

## Map extraction

Select parts or their parent in a loaded map. The preview shows the destination OBJ. Export writes world-space FLVER2 meshes, material references in the MTL and optional textures under Textures. Settings control X reflection, vertical UV flip, centering, texture format and the additional material maps. The task reports skipped models and texture errors.

The viewport supplies the world transforms, bounds and resource sources. If it released the CPU copy, the exporter reopens the source by binder entry path. It stages the files in the chosen folder and checks all destinations before publishing. Replacement requires the user's choice. The publish step restores prior files on an error and retains any backup it cannot restore.

The code is in `ed-maptools/src/extraction`, `sb-render/src/resources/model_source.rs` and `ui/src/editors/maptools/extraction`. The C# references are MapExtractionTool and MapObjExporter.

## Checks

Run `cargo test -p ed-maptools` and `cargo test -p sb-render --lib reopening_a_model`. Use a Vulkan adapter for the loaded-map extraction test. The fixtures include exact OBJ and MTL text, malformed UVs, simultaneous output, list reordering, save, stale edits and generated AC6 files. In the UI suite, `map-lists.spec.ts` exercises Load Lists. Retail files and import into a separate 3D application still need the checks in [To verify](../PROGRESS/to-verify.md).
