# Lua battle simulation and viewport

Open a battle goal in the [Lua Editor](script-lua-editor.md). The Battle Simulation tool reads the current text,
including applied edits that have yet to be saved. Choose a character or NPC, an optional target and a team role.
Changing a situation input reevaluates the act weights. A click plays an act and a double-click opens its source line.
Run the simulation to select acts by weight, fire interrupts, and inspect the resulting steps, skipped goals and events.

## How it works

- `crates/ed-lua/src/battle` joins the existing Lua simulator to the shared character, animation and scene services.
  `script.rs` and `catalog.rs` resolve the script and row choices. `player.rs` and `locomotion.rs` advance steps, turn
  toward a target, handle missing clips, and return the actor to idle. A skipped goal stays visible in the report.
- `viewport` owns the scene, target translation handles and frame clock. `geometry.rs` keeps the distance, bearing
  and target placement in agreement. `walking.rs` handles first person. Escape pauses the walk and leaving restores
  the camera. The Svelte panel releases pointer lock on pause, failure and teardown.
- `time` reads the selected animation's Time Act data, preferring an open editor document over a read from disk.
  Events use the shared behavior, floor-material, projectile and FX services. When a required editor is disabled,
  its events or effects are unavailable and the panel explains why.
- `ui/src/editors/lua/battle` contains the docked viewport, Battle Simulation, First Person and Viewport Filters.
  Model and animation loads happen on workers. A changed script, stale command or replaced viewport cannot install
  an obsolete load. The capture API uses the same scene. A capture blocks changes until the matching pause token
  is restored, and cannot start while a load is in flight.

## Commands

| Name | Purpose |
|---|---|
| `lua/viewport/open` | Open the scene and its viewport lease. |
| `lua/battle/sync` | Recheck the script, simulation and actors and load any changed sources. |
| `lua/battle/state`, `lua/battle/log` | Read current playback, act and interrupt state, or a page of fired events. |
| `lua/battle/choices` | Search characters, NPCs and think rows. |
| `lua/battle/do` | Apply a control change against the revision supplied by the panel. |

## Checks

`parity-app/Generators/LuaViewerRules.cs` records C# placement, naming and viewer rules in
`crates/ed-lua/tests/fixtures/battle`. The Rust tests cover movement, skipped goals, turns, first person and team
cycles. `crates/ed-lua/tests/battle.rs` uses generated models, animation data and PARAM rows and checks discovery,
rendering, interrupts and restoration after capture. Set `SMITHBOX_REQUIRE_GPU=1` to require a graphics adapter.
`ui/e2e/script-lua-viewport.spec.ts` exercises the edited script, situation, playback and first-person controls
through Chromium. The generated project intentionally omits retail assets and the Time Act and FX banks.
