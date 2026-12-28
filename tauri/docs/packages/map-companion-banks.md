# Map companion files

`ed_map::companion` registers the banks for files read and saved alongside the MSB. Loading, dirty state and saving use the same session as map entries. The map tools use these banks through normal edit actions or through the snapshots described below.

## Object banks

`companion/objects` discovers the sources and maps their contents to editor objects. Open maps can share a binder. Save reads the current archive and replaces the affected entries, preserving unrelated members. In Dark Souls II the light, atlas and probe banks can share one split archive.

| Kind | Games | Objects |
|---|---|---|
| AIP | Elden Ring | Invade points in one binder for all maps |
| MPW | Elden Ring | Multiplayer walls |
| FVB | Elden Ring, Nightreign, Armored Core VI | Fog volumes |
| MSLD | Armored Core VI | Area limits and their edges |
| BTAB, BTPB | Dark Souls II, Dark Souls III, Bloodborne | Light atlases and light probes |
| ACB | Dark Souls II | Asset configurations |

The [map actions](../handover/map-editor.md) edit these objects. The light bank itself lives in `session/lights.rs`.

## Other APIs

- `companion::navigation::Snapshot::read` joins NVA placement data, Havok navigation meshes and NVC links in a task. `matches` checks for intervening changes and `replace` applies an edit as one step. `navigation::vanilla` reads the game files.
- `companion::legacy::Snapshot::capture` reads older navigation data, including NVM and NGP. Use `placed` for the map transform, `replace` for edits and `legacy::vanilla` for comparison.
- `companion::nvc` shares a connection document across the maps it joins. `companion::mfr` provides the forbidden regions of Elden Ring.
- `companion::sekiro` supplies collision and object edges, wall and no-jump marks and editing support for collision shape keys.
- `companion::prefab::members` resolves a prefab map to its placed members. Scene code retains their transforms and associates them with the root selection.

## Saving while another program is open

Before replacing an edited object in a shared archive, Smithbox compares that member with the one it
loaded or last saved. It uses a fresh copy of the archive for the write, keeping changes to other members.
It also checks the destinations again before replacing the files. A conflict leaves the edit available in
the session. Copy the external version before deciding how to reconcile the two changes.

The same checks cover MFR and NVC files, Sekiro markings and older navigation data. Undo of a new
file checks that the file still belongs to this edit before moving it to the deleted-file backup.
For a save that writes several physical files, each successful write updates its own record.
If a later file conflicts, undo can restore the successful writes while leaving the conflicting file alone.
See [collision and navigation banks](map-havok-banks.md) for the Havok files.

## Checks

`cargo test --locked -p ed-map --test companion --test havok_banks` covers shared archives, stale edits, undo, bad input, cross-map connections, triangle keys, navigation and saving. The fixtures use synthetic game files.

Run `cargo test --locked -p ed-map --test companion parity::` for the 16 C# cases from `parity-app/Generators/MapCompanionBanks.cs` and a prefab membership test. The replay checks the child lists and the saved paths, binder members, IDs, compression and hashes of uncompressed data. Split archive headers omit the hash because their offsets depend on the compressor.

The C# generator serializes every object bank even before its first edit. The replay explicitly marks these documents for save to exercise the same pass, including expansion of undersized MSLD bounds. The editor normally skips clean documents.

On a project copy, save a changed invade point and verify that other maps' points survive in `other/autoinvadepoint.aipbnd.dcx`. Check shared lighting files in Dark Souls II, ledges and walls in Sekiro and navigation in Dark Souls. See G6, G109 and G111 in [the verification list](../PROGRESS/to-verify.md).
