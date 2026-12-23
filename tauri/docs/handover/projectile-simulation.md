# Projectile simulation: handover

The stream had one package, `visual-projectile-sim`: the backend of the Projectile Editor, in the crate `tauri/crates/ed-projectile`. It works out
what a bullet or spell row fires, where it flies and what it hits, and keeps the editor's selection and playback. It is finished and was checked by
a second agent. Nothing of it can be seen in the program yet, because the page (`visual-projectile-ui`) isn't started.

- **Pull request:** [PR 65](https://github.com/guyathomas/smithbox/pull/65), branch `claude/project-thread-gmn3vc`. There is no unfinished branch.
- **The package's document:** `tauri/docs/packages/visual-projectile-sim.md`. It has the exports, the commands, the differences from C#, the bugs found in
  the C# and what is left to each other package. Read it before using the crate.
- **The C# it follows:** `src/Smithbox.Program/Editors/Projectile Editor/`, the folder `Simulation`, and of `Framework` the files `ProjectileParams.cs`,
  `ProjectileSimulator.cs` and `ProjectileFormat.cs`.

## Next step

`visual-projectile-ui`, in the same crate and in `tauri/ui`. By `tauri/docs/packages.tsv` it also waits for `visual-fx-viewport` and `renderer-viewport-ui`. The row
list, the properties, the settings and the playback bar need neither, only the lines and effects in the 3D view do. What the page has to do is in the
document under "Left to the others". The points that are easy to miss:

- Ask for `projectile/shown` again on `view-changed` of the editors `projectile` and `param`, on a change of its `docs`, on settings and on the language.
- Call `projectile/play` with `Pause` when the editor is hidden.
- The 3D view calls `Simulator::advance` once a frame. Nothing else moves the time.
- The Param Editor has no "Open in Projectile Editor" in its row menu yet. The link `projectile/select/<param>/<row ID>` is handled already.

## What other packages have to know

- Time acts (`script-tae-playback`, `script-tae-effects-combo`) and the Lua Editor use `cast_bullets` and `run` with `SimulationSettings::of`. `script-tae-playback`
  doesn't have `visual-projectile-sim` among its dependencies in `packages.tsv`, and needs it.
- The MCP tools (`core-mcp-tools-data`) have to write the names of `SpellSlot`, `Warnings` and `Ignored` themselves, and the JSON of a bullet.

## Traps

- The order of all arithmetic and of the random numbers is that of the C#. Any "cleaner" formula in `simulation.rs`, `aim.rs` or `hits.rs` changes flights.
  `cargo test -p ed-projectile` compares 650 recorded flights to the last bit on Linux and names the first difference.
- `random.rs` and `queue.rs` copy .NET's seeded `Random` and `PriorityQueue`, oddities included: bullets that are due at the same time come out in the order of
  its heap, and that order shows in the result.
- The reference data comes from `tauri/parity-app/Generators/VisualProjectileSim.cs`. A change of the order it writes in needs the same change in
  `tests/projectile_sim/words.rs` and `flights.rs`.
- After a change of a command's types or their comments: `UPDATE_BINDINGS=1 cargo test -p ed-projectile`.
- On other systems than Linux sines differ in the last bit, so the flights have a tolerance of 0.01 there and up to 32 of them may differ.

## Never verified

- No real game file was read. The rows in the tests are made up, with the layouts of `Assets/PARAM`.
- Not run on a real Windows. An earlier state (15 tests) was built with MinGW and run under Wine. All passed but one, which fails only because MinGW's `fmaf` rounds twice.

For the maintainer:

- `cargo test -p ed-projectile` on Windows. The Projectile Editor and the casts in time acts rest on it.
- Once `visual-projectile-ui` exists, with real game files: one bullet and one spell of each game beside the C# program. Tracks, hits, times and notes have to be the
  same. Dark Souls III differs on purpose: its bullets show their effects here and don't in the C#.
