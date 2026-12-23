# visual-projectile-sim

`ed-projectile/src/projectile_sim`: what a bullet or spell row fires, where it flies and what it hits. It registers the `Editor`
for `projectile` and the commands `projectile/*`. Specification: map-visual-2 §4 and the C# in `Projectile Editor/Simulation`,
`Framework/{ProjectileParams, ProjectileSimulator, ProjectileFormat}` and `Tools/ProjectileSimulationSettings`.

## What it exports

```rust
run(roots: &[i32], lookup: impl FnMut(i32) -> Option<BulletDefinition>, &SimulationSettings) -> SimulationResult    // knows no project
SimulationResult { tracks: Vec<ProjectileTrack>, damage: Vec<DamageEvent>, duration, warnings, ignored, bounds_min, bounds_max }
ProjectileTrack { row_id, name, origin, parent, generation, spawn_time, end_time, end, samples, .. }; .position_at(time); .radius_at(time); .is_active(time)
DamageEvent { time, track, attack, rates }; .flat(); .correction()
SimulationSettings::of(&ProjectileEditorSettings); .target_position_at(time); .target_period(); .is_target_moving()

ProjectileParams::of(&Project) -> Result<Self>; ::new(&Bank, prefers_enemies)                       // any bank, such as the game's own
params.shown(); .spells(); .bullets_of_spells(); .attacks(); .attack_row(id); .attack(id); .bullet(row); .simulate(bullets, &roots, &settings)
is_bullet_param(doc); is_spell_param(doc); ParamRow::new(param, index); ParamRow::with_id(doc, id); label(id, name)
BulletDefinition::of(row, find_attack); BulletDefinition::is_readable(row); AttackDefinition::of(row)
spell_bullets(row) -> Vec<SpellBullet { id, slot }>; cast_bullets(spell, charged) -> Vec<i32>       // for the Time Act Editor's casts
attack_id(row); flight_effect(row); hit_effect(row); child_bullets(row) -> Vec<(field, id)>         // of a bullet row

Simulator                                                                                           // a Part; a shared lock is enough
simulator.shown(&Project) -> Result<Playback { selected, disabled, result, simulation, playing, time }>
simulator.select(&Project, row uid); .clear(..); .enable(.., bullet, bool); .toggle_play(..); .stop(..); .seek(.., time)
simulator.advance(&Project, seconds) -> Result<Playback>                                            // once a frame, from the viewport
format::{color, damage_text, describe_track, notes, track_label, motion_name, orientation_name, surface_name, TARGET_COLOR, ..}
```

Nobody has to tell the simulator that something changed: each call compares the selected row, the bullets that are off, the settings and the
change counts of the bullet, spell and attack params with those of the last simulation, and flies again only when they differ.
`simulation` is another number then. `Arc<SimulationResult>` can be kept after the lock is gone.

Commands: queries `projectile/params` and `projectile/shown` (row, notes, tracks, which setup fields matter); edits
`projectile/select`, `spell-bullet` and `play`. A selection and playback are no steps of the history. Each sends `view-changed`
(`editor: "projectile"`, `view: 0`), and so does the end of playback. Rows are edited with `param/*`; the link `projectile/select/<param>/<row ID>`
selects one, and `save` saves the params.

## How it is checked

`parity-app`: `VisualProjectileSim` runs the C# and records

- 640 simulations of made-up bullets, with odd values such as NaN among them: every sample, hit, end, warning and bound.
- The definitions, attacks, effects and child bullets of made-up rows with the layouts of 11 games.
- 65 steps with the simulator on a made-up Elden Ring project: selecting, spells, playback, param edits, undo, settings, and every text.
- The seeded random numbers, `MathF` and `PriorityQueue`, for the Rust that stands in for them.

On Linux everything has to be equal to the last bit. Elsewhere sines come from another library, so the simulations have a tolerance of 0.01, and
in up to 32 of them a bullet may hit or miss for a difference in the last bit (9 did with every sine changed on purpose).

## What differs from C#

- **A row that never stops firing doesn't hang.** C# counts up to the end of a volley of 1e9 batches or of a wait of -1e9 seconds, step by
  step. Here a simulation ends firing at its 512 bullets, and after 4,000,000 bullets created in flight.
- **"Needs a target" is said also without a target**, which is the only time that it matters. See the bug below.
- A simulation runs when something asks for it, not in the edit of a row, which holds the project.
- While the params are read again the selection stays, and comes back by its ID. C# loses it. A deleted row is let go in both.
- A value that isn't a number (a changed definition) counts as the field's fallback. C# throws in the frame.
- An unused slot of a spell is "999 Name", not "999 Name ()".
- A seek to NaN goes to the start.

As in C#, the first row with an ID is the one that flies, also when a later one with the same ID is selected.

## Bugs in the C#, besides these

- `ProjectileSimulation.cs` 432 masks the ignored behaviours with `None` where it means `~None`. So without a target, a bullet that homes, starts at
  the target or is lobbed never says that it needs one.
- The bullets of a spell show "()" behind those of unused slots, as `PROJECTILE_Slot_None` is empty.

## Left to the others

- visual-projectile-ui: the row list with its filters, the properties, the viewport (lines, effects, sounds of hits), the settings tool. The
  viewport calls `advance` once a frame. The page asks for `projectile/shown` again on `view-changed`, on a change of its `docs` and on a change
  of the settings group. `ProjectileEditor::reveal` and per-view saving belong into `editor.rs`, as an editor is registered once.
- script-tae-effects-combo and the Lua Editor's time acts: `cast_bullets` and `run`, with `SimulationSettings::of` changed as they need.
- core-mcp-tools-data: `ProjectileParams` and `run` have all that its tools need; `format` has the texts.

## For the maintainer to check

1. On Windows: `cargo test -p ed-projectile`. The simulations are compared with a tolerance there.
2. With real files, once the UI is there: one bullet and one spell of each game beside the C# program. Same tracks, hits, times and notes.
   No real param was read here; the layouts are those of the definitions in `Assets/PARAM`.
