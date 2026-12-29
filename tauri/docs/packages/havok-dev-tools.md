# Developer tools

Enable **Developer Tools** in Settings, return to the Project Editor and choose **Developer Panel**.
The panel is in `ui/src/editors/project/developer`, with commands in `crates/ed-tools/src/developer`.
It can open without a project. Commands that need a project's banks are offered for an open project.
The backend also checks the developer setting.

## Sources and outputs

| Commands under `developer/` | What they use |
|---|---|
| `generate` | A dictionary from an unpacked game directory or UXM list file, XML from a directory of PARAMDEFs, or the base or DLC world map layout. |
| `params`, `wiki` | The active PARAM bank, selection, definitions and metadata. |
| `validate` | Vanilla MSB, BTL, NVA and GPARAM round trips, saved PARAM definitions and selected or all PARAM padding checks. |
| `materials` | Material definitions and texture groups from the open project's material bank. |
| `resources`, `resources/clear` | Mesh and texture load history, loading status and memory counters. Clearing history leaves the resources loaded. |
| `kit`, `kit/open`, `kit/close`, `kit/export` | Separate read-only game sources with their own game folders and file dictionaries. |

The round-trip validators compare decompressed bytes. Their optional original and reserialized copies go in
`.tests/<format>-mismatches` under the project. The generators, material dumps and Developer Kit exports
use the output folder selected in the panel. Existing destinations need explicit overwrite permission.
Changing the Kit settings requires opening the sources again. A new generation invalidates outstanding exports.
Publication checks the destination against configured games, opened sources and game folders in Smithbox's
project list, including folders added during an export.

The Kit validates file dictionaries, finds Havok material descriptors in collision archives and lists
SpeedTree, grass and EDGE assets.
For Elden Ring, **Strip Trees** and **Strip Grass** read the corresponding asset lists and export map copies
without those asset placements. Other part types with matching names are retained. Map exports preserve the
relative paths and source compression and refuse to descend through a directory link. The C# grass command
stops after loading its list. The Rust implementation also writes the filtered copies.

## Checks

`parity-app/Generators/DeveloperTools.cs` generates the reference outputs in
`crates/ed-tools/tests/fixtures/developer`. The developer unit tests and `crates/ed-tools/tests/developer.rs`
cover the generators, byte comparisons, assets, game isolation, stale sources, map copies and publication
guards. `developer.test.ts` checks panel behavior including a picker that finishes after a tab change.
`ui/e2e/havok-dev-tools.spec.ts` opens the panel without a project, compares the DLC layout with its C# hash
and validates a synthetic file dictionary.
