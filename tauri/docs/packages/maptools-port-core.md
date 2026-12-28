# Map Port

In a target project, open the Map Editor’s Map Port tool. Select a source game, a saved project of that game, and the source and target maps. Set the translation and the parts to include. The source comes from files on disk. Save any source edits that should go into the port first.

- Elden Ring accepts Dark Souls Remastered, Bloodborne, Dark Souls III, Sekiro, The Duskbloods network test and Nightreign. Nightreign accepts Elden Ring.
- An open destination must be unloaded. The tool uses the Map Editor’s unload prompt. Object conversion also needs the destination’s AssetEnvironmentGeometryParam loaded in the Param Editor.
- By default the tool keeps existing parts. Clearing removes the original placements, keeps player starts and project additions, and clears references to removed parts. Removing that option on a later run restores recorded parts and fills the reference slots that are still empty.
- Clearing stops if a changed game object cannot be restored, a user-created event refers to it or a reference slot no longer matches the game. Review those changes on a copy of the target project before clearing it.
- The project keeps a manifest and timestamped reports under `.smithbox/port`. The manifest reserves stable model, asset, texture and material allocations and records what to remove on a repeat run.
- A repeat import checks the previous models, placements and lighting region. It stops before writing if they changed or another entry now refers to a placement it would remove. Keep those edits in a separate copy or move your additions to an independent model before repeating the import. Unrelated edits can stay in the target map.
- The manifest records file digests for dedicated model and texture files. Shared binders keep a digest per generated material, texture or collision member. The tool can preserve unrelated additions and refuses to replace a modified member. A number in an old manifest alone cannot prove ownership.
- On a repeat import Smithbox checks the names and values of the asset rows in the Param Editor. It skips identical rows and refuses to replace edited or duplicate rows. If the previous port was undone or never saved, missing rows can be added again.
- For a manifest created by the C# editor, first repeat the original import with the same source files and settings. Smithbox checks that the regenerated placements and existing asset rows match and records their state. Later imports can use different offsets or options.
- The destination MSB, converted files, manifest and report are staged together. Before publication the tool verifies readback, reserves destinations, checks open documents and compares the project’s files with the ones used to build the result. Asset row changes share one undo step in the Param Editor. Save the params there to write regulation.bin. Undoing row edits leaves the ported files in place.

The progress panel shows the latest 120 lines during conversion. The report records the source, destination, settings,
notes and conversion warnings. On failure or cancellation Smithbox attempts to create a separate diagnostic report.
This write cannot replace an earlier report or publish a partial conversion. If the file cannot be created, the original
error remains visible. Warnings about refreshing an editor after a successful save appear in the result panel.

`parity-app/Generators/MaptoolsPort.cs` runs linked C# converters to produce the fixtures under `crates/ed-maptools/tests/fixtures/port`. `crates/ed-maptools/tests/port.rs` and its placement tests cover those examples and an end-to-end port between two synthetic projects. The browser tests cover the project and map controls, option gating, a finite offset, the report and the unload prompt. The conversion code and UI received independent review. Comparing two complete commercial game installations remains a separate check.
