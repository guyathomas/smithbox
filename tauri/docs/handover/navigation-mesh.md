# Handover: navigation meshes

Written on 2026-12-23 for an agent that knows nothing of the sessions before. A navmesh is the set of polygons that characters of
the game walk on. The Navigation tool of the map editor shows, checks, edits, joins and generates them. This page is about the
code behind that tool. Its pages (`maptools-nav-ui-*`) are not started.

There are three kinds of files: Havok navmeshes with an NVA and NVC files (Bloodborne, Dark Souls III, Sekiro, Elden Ring, Armored
Core VI, Nightreign, Duskbloods), NVM files with MCP and MCG (Demon's Souls, Dark Souls), and NGP files (Dark Souls II).

## State

| Package | Where | State |
|---|---|---|
| maptools-recast | `crates/sb-recast` | done, checked by other agents, pull request 56 |
| maptools-nav-model | `crates/sb-navmesh/src/nav_model` | done, checked by another agent, its findings fixed. Commit 7c06e185, goes into the next pull request of branch `claude/project-thread-a23bqg` |
| maptools-nav-rules | `src/nav_rules`, and `src/nav_stitch` for joining navmeshes | all written and equal to C# in its tests, **not checked by a second agent** |
| maptools-nav-nvm | `src/nav_nvm` | the same, but for adding and removing faces, which is not started |
| maptools-nav-ngp | `src/nav_ngp` | the same, but for regenerating, which is not started |
| maptools-nav-generate | `src/nav_generate` | the same for the first half of generating, from collision to polygons. The second half is not started |

The five modules without a check are in one crate that builds, and all 54 tests pass. All reference data was made again with the C#
code after they were joined, and nothing changed. They are in `sb-navmesh.bundle` beside this page (branch `nav-model`; `nav-model-only`
is the checked package alone):

    git fetch /mnt/project-files/handover/navigation-mesh/sb-navmesh.bundle nav-model:navmesh-unfinished

They also go to branch `claude/project-thread-a23bqg`, once the pull requests before them are merged. If that branch has a commit
"Navigation crate: rules, stitching, NVM, NGP and polygons, not checked", use the branch and not the bundle.

Every module has a page in `docs/formats`: recast, nav-model, nav-rules, nav-stitch, nav-nvm, nav-ngp, nav-generate. Each says what is
ported, what differs from C# on purpose, which faults of C# are kept, and what no test shows. Read the page of a module first. The
check reports are `recast-check.md` and `nav-model-check.md`.

## Next steps, in this order

1. A second agent checks the five modules, one at a time, against the C# files in
   `src/Smithbox.Program/Editors/Map Editor/Tools/Navigation/`. `docs/map-maptools-2.md` says which files belong to which package.
   Begin with `nav_rules`, since the others use it, and in it with `clearance` (how large a character can pass where), where no
   deliberate mistake was tried.
2. NavigationFaceAdd.cs and NavigationFaceRemove.cs (package maptools-nav-nvm). They serve both Havok and NVM meshes. nav-nvm.md has
   a section on what the NVM part needs.
3. The second half of generating (package maptools-nav-generate), in this order: `Generate` and `BuildMesh` in NavigationGenerator.cs
   from line 707, `NavGenFile`, NavigationLinkGenerator.cs, NavigationRegenerate.cs, NavigationNgpRegenerate.cs. The last section of
   nav-generate.md and of nav-ngp.md says which functions are ready for them.

## What other packages have to know

- `ed-maptools` (the pages): the model is `nav_model::NavigationMap`, made by `nav_model::read`. For undo take a
  `nav_model::edit::ConnectionState` before an edit. A `ModelEdit` returns the files to replace; the map still has the old ones.
- Joining navmeshes: `nav_stitch::plan`, show the plan, make each of `plan.new_nvcs` with `new_nvc` and add it at the end of
  `NavigationMap::nvcs`, take a `ConnectionState`, then `apply`. Rebuilding the gates after it (`gates::rebuild_pairs`) is up to
  the caller, as in C#.
- `map-companion-banks` waits for the NVM and NGP modules. Nothing joins `sb-msb` to `nav_nvm::read` yet: it takes
  the function that reads the parts of an MSB from its caller.
- `NavigationMap` has a private field, so copy one and change the copy; `NavigationMap { map_id, ..other }` doesn't compile
  outside the crate.

## Traps

- **.NET's order and rounding.** `List.Sort` is unstable. Where equal elements can occur, use `sb_recast::sort_unstable_dotnet`. Products of
  matrices and `Transform` fuse multiply and add; use `sb_io::numerics`.
- **One generator at a time.** `dotnet run --project parity -c Release-linux -p:Only=MaptoolsNavRules -- MaptoolsNavRules` compiles only
  that file and `NavWorld.cs`, so a generator can't use a class of another one.
- **Size of the fixtures.** Those of `sb-navmesh` are 1.85 MB together, and the limit we were given is about 2 MB. Make cases on both
  sides from a number (as `nav_stitch/soups.jsonl` does), and keep only hashes of the results.
- **Deliberate mistakes find gaps.** 54 of 128 in `nav_model` passed all tests at first. The lists of mistakes and the scripts that
  try them are in `mistakes/` beside this page. Paths in the scripts are those of the old machine and have to be changed. In
  `nav_stitch/muts.txt` leave out those for blocker.rs, which is gone: `nav_generate::NavBlocker` is used for both.
- `nav_rules::cost_graph::graph_of` and `cost_graphs` in `nav_model/edit.rs` pick the files with a cost graph by the same rule. Change
  both or join them.
- A busy machine makes page tests fail (`shell.test.ts`, timeouts while loading). Run `sh ci/check.sh` alone.

## Not verified

- No real game file was read by any of this. The test maps are small ones that the C# code made (`parity/NavWorld.cs`), of a few
  dozen faces.
- Everything ran on Linux only. C# takes sines and cosines from the C library of the system, so on Windows the last bit of
  a slope limit can differ. That can only matter for a triangle that is exactly at the limit.
- The speed of `nav_rules::clearance` on meshes as large as the games'.
- After the check of `nav_model` its tests got new cases, but the 54 mistakes weren't tried again with them.
- `nav_ngp`: no deliberate mistake was tried at all. `nav_generate`: one of about 120.

For the maintainer. Nothing of this shows in the program yet, so all of it can wait for the pages of the Navigation tool:

- G9 (nav meshes of Dark Souls III and later survive an edit and a save, and the C# program opens them), and for the same reason
  one map each of Bloodborne and Armored Core VI. Every nav mesh edit rests on it.
- An edit and a save of a navmesh of Demon's Souls or Dark Souls (NVM, MCP, MCG) and of Dark Souls II (NGP), opened again in the C#
  program and walked on in the game. `nav_nvm` and `nav_ngp` rest on it.
- On Windows, a navmesh generated from the collision of a real map looks the same as the one the C# program makes with the same
  settings. `sb-recast` and `nav_generate` rest on it. Needs the second half of generating.
