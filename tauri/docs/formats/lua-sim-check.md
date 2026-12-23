# Check: lua-sim

What the agent that checked it reported, as a second reader who hadn't seen it before. It had about 45 minutes.

## Problems

- **Where:** src/sim/interrupts.rs, LuaInterrupts::fire **Problem:** LuaInterrupts.Fire does nothing in the C# while the viewer has no
  character (Viewer.Self is null). Here the goal's Interrupt ran without a scene. The report didn't name it. `fire` now returns nothing
  for a world without a scene, tested by nothing_reacts_without_a_scene. **Fixed:** true
- **Where:** src/sim/situation.rs **Problem:** Nothing could carry the values of the inputs over to the situation read after an edit, as
  LuaBattleView.Rebuild does. The rules are easy to get wrong in the editor's package (same key and kind; a choice that is no longer
  offered gives way to the new default). Added LuaSituation::keep_values_of, tested by values_are_kept_after_an_edit. **Fixed:** true
- **Where:** tests/ **Problem:** The report's "129 of 134 changes make a test fail" says more than the tests did. Of 45 other changes, 17
  went unnoticed: which of two functions of the same name counts, an Interrupt under both spellings, what stays of a variable, a return
  of several values, the clock's cooldown after an act that is picked again, and more. Added 4 scripts to goals.json and the test
  interrupts_and_picks_set_the_clocks. 16 of the 17 make a test fail now, and the last one changes nothing: it matters only for an
  NpcParam with a gap in its spEffectID fields, and none of the paramdefs has one. **Fixed:** true
- **Where:** LuaWorld, for whoever calls it **Problem:** LuaBattleView gives its situation the viewer as the scene also when it shows no
  character, but the simulation and the interrupts stop then. The report didn't say that the caller has to pass a scene to the one and
  none to the others. It does now, under "For the packages on top". **Fixed:** true
- **Where:** src/sim/situation.rs, LuaSituation::new **Problem:** It reads the script's own locals under the same limit as a run, but
  nothing says so when it is cut off there. Only a script made for it gets that far. The report names it now. **Fixed:** false
- **Where:** src/sim/simulation.rs, LuaSimulation::update **Problem:** Told that NaN seconds have passed, the C# never starts the next act,
  and here it does. No caller can give it that. **Fixed:** false
- **Where:** src/sim/plan.rs **Problem:** PlanAct compares goal names in .NET's culture-sensitive way. `starts_with_culture` follows
  that for the two halfwidth voicing marks only, not for characters .NET ignores, such as a soft hyphen in a quoted goal name. The comment
  in sb-lua says so. Shift-JIS, which the editor saves scripts in, has no such characters. **Fixed:** false

## Can the later users be ported on it

From reading LuaBattleView, LuaViewer and LuaActPlayer where they use these classes, and searching LuaTimeAct, the First Person files and
CharacterScaleTool for their uses: yes, with `keep_values_of` added, nothing more is missing.

- LuaBattleView: `evaluate`, `plan_act`, `tables`, `interrupt_types`, `observed_sp_effects`, `keep_values_of`. It remembers the NpcParam row
  of each script by its ID. `LuaNpc` has the row's id in the param editor, and the param gives the ID for it.
- LuaViewer: `LuaScene` and `LuaNpcState` have what ILuaScene and ILuaNpc have. `candidates`, `masks` and `source` are for its character.
- LuaActPlayer: the steps, `turn_velocity`, `clip_started` and `finished`. The actions have to be carried out in their order.
- LuaTimeAct: `behavior_variation`, and `sp_effect_activated` for its event.
- First Person Mode: `target_sp_effect_activated`, and `fire` with `LuaFiredBy::Player`.

## Remaining risks

- No script of a game was available. All scripts are made up, by the first agent or by me.
- Nothing ran with a viewer, a character, a clip or a TAE, and nothing on Windows. First Person Mode was only read, in parts.
- My scripts never made the C# throw an exception, so those cases rest on the first agent's comparison.
- My fights used the first agent's C# program that plays them, so a mistake in it would be in both. The scripts in them were mine.
- `keep_values_of` was written from reading LuaBattleView.Rebuild. It wasn't compared by running that, which needs the window.
- The params of DS2, NR, DS1 (the first version), DB and DB_NT weren't tried.
- A script that makes the C# hang or overflow its stack has no result to compare with. The Rust ends it and says so.
- An act's odds chain takes a little more than in proportion: 14 MB took 1.8 s, 60 MB 12 s. An act with 160,000 sub-goals is cut off, and
  says so. With 80,000 it isn't.
- The text for LUA_Situation_Too_Much is still missing in `assets/Localization`, and none of the types implement serde's traits.

## Tests

Final state, run by me: `cargo test -p ed-lua --locked` gives 27 passed, 0 failed (9 in tests/sim.rs, 10 in tests/sim_hostile.rs, 8 in
tests/sim_npc.rs). `cargo test -p sb-lua --locked` gives 20 passed, 0 failed. `cargo clippy -p ed-lua -p sb-lua --all-targets --locked --
-D warnings` and `cargo fmt --all --check` are clean. The fixtures were regenerated: 11 files, 484,856 bytes. 10 came out identical, and
goals.json has the 4 new cases at its end and is otherwise the same. A second run gave the same bytes.

Also checked, with temporary tools that aren't in the repository:

- I read the five C# files method by method beside the Rust. What differs beyond the declared differences is listed above.
- 161,000 random scripts from a generator of my own, 85,169 of them with a battle goal, went through both programs. For each, a random row
  of steps: inputs, scenes and characters set (also NaN, infinity and 1e300), weights, plans, functions, interrupts and the answers of
  scene and character. 2,146,769 lines, no difference, and at most 0.03 s for a script here. The last 40,000 ran on the final code.
- 5,703 fights with such scripts: 866,856 frames and 91,419 interrupts, no difference. All but the first 1,356 ran on the final code.
- 210 made-up projects with random NpcParam, NpcThinkParam and SpEffectParam rows, 30 each of DES, DS1R, BB, DS3, SDT, ER and AC6: 21,879
  lines, no difference.
- 40,000 damaged scripts and rows of random tokens on a 256 KB stack: no panic, at most 0.012 s. 12 shapes of large scripts of up to 60
  MB: the time grows with the size, except as said above. For deep nesting, endless loops and functions that call each other in circles I
  read and ran the first agent's tests in tests/sim_hostile.rs, and added none.
- I made 55 deliberate changes to the Rust, one at a time. 28 of the first 45 made a test fail, and 44 do now. The other 10 were made with
  the added tests: 9 made a test fail. The last removes an early way out after a run is cut off, and changes nothing the tests can show.
  All were undone.

Not done for lack of time: exceptions of the C# with my own scripts, fights with a C# program of my own, and more than 55 changes.
