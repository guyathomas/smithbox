# Handover: navigation meshes

A navmesh is the set of polygons that characters can walk on. The Map Editor's Navigation tool shows, checks, edits, joins
and generates them. The map tools live in `crates/ed-maptools/src/nav`. The shared algorithms and tests live in `crates/sb-navmesh`.

There are three kinds of files: Havok navmeshes with an NVA and NVC files (Bloodborne, Dark Souls III, Sekiro, Elden Ring, Armored
Core VI, Nightreign, Duskbloods), NVM files with MCP and MCG (Demon's Souls, Dark Souls), and NGP files (Dark Souls II).

## State

| Package | Where | State |
|---|---|---|
| maptools-recast | `crates/sb-recast` | done, pull request 56 |
| maptools-nav-model | `crates/sb-navmesh/src/nav_model` | done, pull request 56 |
| maptools-nav-rules | `src/nav_rules`, and `src/nav_stitch` for joining navmeshes | implemented and covered by both reference suites |
| maptools-nav-nvm | `src/nav_nvm` and `src/nav_faces` | implemented and covered by both reference suites |
| maptools-nav-ngp | `src/nav_ngp` | implemented and covered by both reference suites |
| maptools-nav-generate | `src/nav_generate` | implemented and covered by both reference suites |

The navigation modules use the API shared with the Map Editor. Both the focused fixtures and the randomized C# scripts exercise
this implementation. The reports in `docs/formats` cover recast, nav-model, nav-rules, nav-stitch, nav-nvm, nav-ngp, nav-generate.
Each says what is ported, what differs from C# on purpose, and what no test shows. Read the page of a module first.
`docs/map-maptools-2.md` says which C# files belong to which package. NavigationFaceAdd.cs and NavigationFaceRemove.cs belong to
maptools-nav-nvm, and serve both Havok and NVM meshes.

## Editing in the Map Editor

With a map that has navigation data, **Settings → Object filters → Navmeshes** and **Navigation → Show overlay**
control the same drawing. **Navmesh models** controls the original map geometry separately. Closing the last Navigation
panel in a view releases mouse input and leaves the drawing visible if enabled. Reopening it restores the chosen map,
opacity and layers. Unloading the map releases its navigation session.

Each map keeps its own pending vertex edits in the current view. The header identifies maps with pending work, even
after switching maps or tabs. Choose the named map, then commit or discard the edits on the **Edit** tab before
unloading it. Saving a map only writes committed edits. The **Check** tab can frame the gate, face or mesh behind an
issue. Run the check again after editing to refresh stale results.

The command tests live in `crates/ed-maptools/tests/nav.rs` and `tests/nav/legacy.rs`. The browser path is
`ui/e2e/map-navigation.spec.ts`.

## What other packages have to know

- `ed-maptools` (the pages): the model is `nav_model::NavigationMap`, made by `nav_model::read`. For undo take a
  `nav_model::edit::ConnectionState` before an edit. A `ModelEdit` returns the files to replace; the map still has the old ones.
- Joining navmeshes: `nav_stitch::plan`, show the plan, make each of `plan.new_nvcs` with `new_nvc` and add it at the end of
  `NavigationMap::nvcs`, take a `ConnectionState`, then `apply`. Rebuilding the gates after it (`gates::rebuild_pairs`) is up to
  the caller, as in C#.
- `ed_map::companion` makes these models of an open map and puts edited ones back.
  See `crates/ed-map/src/companion/navigation` and `crates/ed-map/src/companion/legacy`.
- `NavigationMap` has a private field, so copy one and change the copy; `NavigationMap { map_id, ..other }` doesn't compile
  outside the crate.

## Traps

- **.NET's order and rounding.** `List.Sort` is unstable. Where equal elements can occur, use `sb_recast::sort_unstable_dotnet`. Products of
  matrices and `Transform` fuse multiply and add; use `sb_io::numerics`.
- **One generator at a time.** `dotnet run --project parity -c Release-linux -p:Only=MaptoolsNavRules -- MaptoolsNavRules` compiles only
  that generator with the shared `NavWorld.cs` and `NavScript.cs` helpers. Use the `Scripts` suffix on `MaptoolsNavRules`,
  `MaptoolsNavGenerate`, `MaptoolsNavNvm` or `MaptoolsNavNgp` to regenerate the randomized cases.
- **Size of the fixtures.** Those of `sb-navmesh` should stay below 4 MB together. Make cases on both sides from the same steps, and
  keep only hashes of the results.
- **Maps change when a generator runs.** Another version of .NET compresses the files under `tests/fixtures/maps` in another way, with
  the same contents. Take those changes back with `git checkout`.
- **Deliberate mistakes find gaps.** 54 of 128 in `nav_model` passed all tests at first. The lists of mistakes and the scripts that
  try them are on the branch `claude/handover-check-tools`, in `navigation-mesh/mistakes`. Paths in the scripts are those of the old machine and have to be changed. They name the
  functions of an earlier version, so some paths need updating.
- A busy machine makes page tests fail (`shell.test.ts`, timeouts while loading). Run `sh ci/check.sh` alone.

## Not verified

- No real game file was read by any of this. The test maps are small ones that the C# code made (`parity/NavWorld.cs`), of a few
  dozen faces.
- Everything ran on Linux only. C# takes sines and cosines from the C library of the system, so on Windows the last bit of
  a slope limit can differ. That can only matter for a triangle that is exactly at the limit.
- The speed of `nav_rules::clearance` on meshes as large as the games'.
- After the check of `nav_model` its tests got new cases, but the 54 mistakes weren't tried again with them.

The maintainer should check the following on retail game files.

- G9 (nav meshes of Dark Souls III and later survive an edit and a save, and the C# program opens them), and for the same reason
  one map each of Bloodborne and Armored Core VI. Every nav mesh edit rests on it.
- An edit and a save of a navmesh of Demon's Souls or Dark Souls (NVM, MCP, MCG) and of Dark Souls II (NGP), opened again in the C#
  program and walked on in the game. `nav_nvm` and `nav_ngp` rest on it.
- On Windows, a navmesh generated from the collision of a real map looks the same as the one the C# program makes with the same
  settings. `sb-recast` and `nav_generate` rest on it.
