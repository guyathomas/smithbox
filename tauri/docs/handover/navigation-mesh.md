# Handover: navigation meshes

Written on 2026-12-23 for an agent that knows nothing of the sessions before. A navmesh is the set of polygons that characters of
the game walk on. The Navigation tool of the map editor shows, checks, edits, joins and generates them. This page is about the
code behind that tool. Its pages (`maptools-nav-ui-*`) are not started.

There are three kinds of files: Havok navmeshes with an NVA and NVC files (Bloodborne, Dark Souls III, Sekiro, Elden Ring, Armored
Core VI, Nightreign, Duskbloods), NVM files with MCP and MCG (Demon's Souls, Dark Souls), and NGP files (Dark Souls II).

## State

| Package | Where | State |
|---|---|---|
| maptools-recast | `crates/sb-recast` | done, pull request 56 |
| maptools-nav-model | `crates/sb-navmesh/src/nav_model` | done, pull request 56 |
| maptools-nav-rules | `src/nav_rules`, and `src/nav_stitch` for joining navmeshes | done, written again on 2026-12-27 |
| maptools-nav-nvm | `src/nav_nvm`, and `src/nav_rules/face_add.rs` and `face_remove.rs` | done, written again on 2026-12-27 |
| maptools-nav-ngp | `src/nav_ngp` | done, written again on 2026-12-27 |
| maptools-nav-generate | `src/nav_generate` | not started |

There was a first version of the last four, in a patch beside this page that was never in the repository. It is lost, so they are being
written again from the C#, in the order of the table. Every module has a page in `docs/formats`: recast, nav-model, nav-rules, nav-stitch, nav-nvm, nav-ngp.
Each says what is ported, what differs from C# on purpose, and what no test shows. Read the page of a module first.
`docs/map-maptools-2.md` says which C# files belong to which package. NavigationFaceAdd.cs and NavigationFaceRemove.cs belong to
maptools-nav-nvm, and serve both Havok and NVM meshes.

## What other packages have to know

- `ed-maptools` (the pages): the model is `nav_model::NavigationMap`, made by `nav_model::read`. For undo take a
  `nav_model::edit::ConnectionState` before an edit. A `ModelEdit` returns the files to replace; the map still has the old ones.
- Joining navmeshes: `nav_stitch::plan`, show the plan, make each of `plan.new_nvcs` with `new_nvc` and add it at the end of
  `NavigationMap::nvcs`, take a `ConnectionState`, then `apply`. Rebuilding the gates after it (`gates::rebuild_pairs`) is up to
  the caller, as in C#.
- Nothing joins `sb-msb` to `nav_nvm::read` and `nav_ngp::read` yet: they take the navmesh parts of an MSB from their caller,
  which will be `map-companion-banks`.
- `NavigationMap` has a private field, so copy one and change the copy; `NavigationMap { map_id, ..other }` doesn't compile
  outside the crate.

## Traps

- **.NET's order and rounding.** `List.Sort` is unstable. Where equal elements can occur, use `sb_recast::sort_unstable_dotnet`. Products of
  matrices and `Transform` fuse multiply and add; use `sb_io::numerics`.
- **One generator at a time.** `dotnet run --project parity -c Release-linux -p:Only=MaptoolsNavRules -- MaptoolsNavRules` compiles only
  that file, `NavWorld.cs` and `NavScript.cs`, so a generator can't use a class of another one.
- **Size of the fixtures.** Those of `sb-navmesh` should stay about 3 MB together. Make cases on both sides from the same steps, and
  keep only hashes of the results.
- **Maps change when a generator runs.** Another version of .NET compresses the files under `tests/fixtures/maps` in another way, with
  the same contents. Take those changes back with `git checkout`.
- **Deliberate mistakes find gaps.** 54 of 128 in `nav_model` passed all tests at first. The lists of mistakes and the scripts that
  try them are on the branch `claude/handover-check-tools`, in `navigation-mesh/mistakes`. Paths in the scripts are those of the old machine and have to be changed. They name the
  functions of the lost version, so not all fit.
- A busy machine makes page tests fail (`shell.test.ts`, timeouts while loading). Run `sh ci/check.sh` alone.

## Not verified

- No real game file was read by any of this. The test maps are small ones that the C# code made (`parity/NavWorld.cs`), of a few
  dozen faces.
- Everything ran on Linux only. C# takes sines and cosines from the C library of the system, so on Windows the last bit of
  a slope limit can differ. That can only matter for a triangle that is exactly at the limit.
- The speed of `nav_rules::clearance` on meshes as large as the games'.
- After the check of `nav_model` its tests got new cases, but the 54 mistakes weren't tried again with them.

For the maintainer. Nothing of this shows in the program yet, so all of it can wait for the pages of the Navigation tool:

- G9 (nav meshes of Dark Souls III and later survive an edit and a save, and the C# program opens them), and for the same reason
  one map each of Bloodborne and Armored Core VI. Every nav mesh edit rests on it.
- An edit and a save of a navmesh of Demon's Souls or Dark Souls (NVM, MCP, MCG) and of Dark Souls II (NGP), opened again in the C#
  program and walked on in the game. `nav_nvm` and `nav_ngp` rest on it.
- On Windows, a navmesh generated from the collision of a real map looks the same as the one the C# program makes with the same
  settings. `sb-recast` and `nav_generate` rest on it. Needs the second half of generating.
