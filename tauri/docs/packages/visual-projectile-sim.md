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
simulator.select(&Project, row uid); .clear(..); .enable(.., spell uid, bullet, bool); .toggle_play(..); .pause(..); .stop(..); .seek(.., time)
simulator.advance(&Project, seconds) -> Result<Playback>                                            // once a frame, from the viewport
format::{color, damage_text, describe_track, notes, track_label, motion_name, orientation_name, surface_name, TARGET_COLOR, ..}
```

Nobody has to tell the simulator that something changed: each call compares the selected row, the bullets that are off, the settings and the
change counts of the bullet, spell and attack params with those of the last simulation, and flies again only when they differ.
`simulation` is another number then. `Arc<SimulationResult>` can be kept after the lock is gone.

Commands: queries `projectile/params` and `projectile/shown` (row, notes, tracks, which setup fields matter); edits
`projectile/select`, `spell-bullet` and `play` (`Toggle`, `Pause`, `Stop`, `Seek`). A selection and playback are no steps of the history. Each sends `view-changed`
(`editor: "projectile"`, `view: 0`), and so does the end of playback. Rows are edited with `param/*`; the link `projectile/select/<param>/<row ID>`
selects one, and `save` saves the params.

## How it is checked

`parity-app`: `VisualProjectileSim` runs the C# and records

- 650 simulations of made-up bullets, with odd values such as NaN among them: every sample, hit, end, warning and bound.
- The definitions, attacks, effects and child bullets of made-up rows with the layouts of all 13 games.
- 70 steps with the simulator on a made-up Elden Ring project: selecting, spells, playback, param edits, undo, settings, and the texts of
  tracks, damage and names. Which params a Dark Souls II project has for this. The notes are compared with the English texts by hand.
- The seeded random numbers, `MathF` and `PriorityQueue`, for the Rust that stands in for them.

On Linux everything has to be equal to the last bit. Elsewhere sines come from another library, so the simulations have a tolerance of 0.01, and
in up to 32 of them a bullet may hit or miss for a difference in the last bit (9 did with every sine changed on purpose).

## What differs from C#

- **A row that never stops firing doesn't hang.** C# counts up to the end of 1e9 volleys or of a wait of -1e9 seconds, step by step, and of
  more than 2^31 volleys it fires none. Here a simulation ends firing at its 512 bullets, and after 4,000,000 bullets created in flight.
- **Dark Souls III's effects and magic falloff are read.** Its fields are `sfxIdBullet`, `sfxIdHit` and `magicDamageDamp`, which C# doesn't
  know, so that its bullets never show an effect.
- **"Needs a target" is said also without a target**, which is the only time that it matters. See the bug below.
- A simulation runs when something asks for it, not in the edit of a row, which holds the project.
- `projectile/spell-bullet` names the spell and fails when another row is selected since.
- While the params are read again the selection stays, and comes back by its ID. C# loses it. A deleted row is let go in both.
- A value that isn't a number (a changed definition) counts as the field's fallback. C# throws in the frame.
- An unused slot of a spell is "999 Name", not "999 Name ()".
- A seek to NaN goes to the start.

As in C#, the first row with an ID is the one that flies, also when a later one with the same ID is selected.

## Bugs in the C#, besides these

- `ProjectileSimulation.cs` 432 masks the ignored behaviours with `None` where it means `~None`. So without a target, a bullet that homes, starts at
  the target or is lobbed never says that it needs one.
- The bullets of a spell show "()" behind those of unused slots, as `PROJECTILE_Slot_None` is empty.
- Sekiro and Armored Core VI mark lobbed bullets with `isHowitzer`, which is never read. They fly straight, also here, and without a note.
  Their limits are in other fields (`elevationMinAngle`, `initMinVellocity`), and whether the same arithmetic holds isn't known.

## Connections with the other packages

- visual-projectile-ui: the row list with its filters, the properties, the viewport (lines, effects, sounds of hits), the settings tool. The
  viewport calls `advance` once a frame. The page asks for `projectile/shown` again on `view-changed` of `projectile`
  and of `param` (the params were read again, with other ids), on a change of its `docs`, on a change of the settings group and on
  `locale-changed`. When the editor is hidden it calls `play` with `Pause` (C#: `Suspend`). "Open in Param Editor" of a track is
  `param/select/-1/<bullets.name>/<track.id>`. The Param Editor's row menu offers "Open in Projectile Editor" for the params of
  `projectile/params` (C# `ParamRowWindow.cs` 1529). The [UI](visual-projectile-ui.md) and `ProjectileEditor`
  provide the link and share the Param Editor's save operation.
- script-tae-effects-combo and the Lua Editor's time acts: `cast_bullets` and `run`, with `SimulationSettings::of` changed as they need.
- script-tae-playback: `spells` and `cast_bullets` for the status of a cast (`TimeActEventResolver.GetMagicStatus`). `packages.tsv` doesn't
  have that dependency yet.
- core-mcp-tools-data: `ProjectileParams` and `run` give what its tools show. The names of `SpellSlot`, `Warnings` and `Ignored`, which C#
  writes with `ToString`, and the JSON of a `BulletDefinition` are in `sb-servers/src/mcp_host/data/projectiles`.

## For the maintainer to check

1. On Windows: `cargo test -p ed-projectile`. The simulations are compared with a tolerance there. (Built with MinGW and run under Wine
   all passed but the one of `Lerp`, as MinGW's `fmaf` rounds twice.)
2. With real files, once the UI is there: one bullet and one spell of each game beside the C# program. Same tracks, hits, times and notes.
   No real param was read here; the layouts are those of the definitions in `Assets/PARAM`.
