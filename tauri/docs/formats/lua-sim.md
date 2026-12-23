# Port: lua-sim

What the agent that wrote it reported, with the corrections of the one that checked it (`lua-sim-check.md`). Package
script-lua-sim: a battle goal read from an AI script, the situation it is in, what its acts and interrupts do, and the simulation that
lets it fight.

## Crate

ed-lua (new), module `sim`

## Ported

From `src/Smithbox.Program/Editors/Lua Editor/Framework/`, all of it but what "Not ported" lists:

- LuaBattleGoal.cs: `battle_goal.rs`
- LuaSituation.cs: `situation.rs` (inputs, and the ways in), `machine.rs` (running functions), `plan.rs` (steps, the Interrupt),
  `world.rs` (scene and character queries), `value.rs`, `numbers.rs`, `code.rs`
- LuaInterrupts.cs: `interrupts.rs`
- LuaNpc.cs: `npc.rs`, with UsersOf of `Data/LuaData.cs`
- LuaSimulation.cs: `simulation.rs`
- LuaDefinitionIndex.cs, the part that gives LuaSituation aicommon's constants and functions: `LuaLibrary::add`
- `message.rs` is new: the texts as keys with arguments, and in English, as in `sb_lua::lua_lang`

It is logic without a page: no commands, no `register`, no TypeScript bindings. See "For the packages on top".

`LuaNpc` reads the params from ed-param's `ParamBanks`. `docs/crates.txt` has ed-param before ed-lua, and `packages.tsv` lists
param-bank as a dependency of this package, so no trait was needed there.

## Not ported

- **Item:** LuaActPlayer, LuaTimeAct, LuaViewer, First Person Mode **Reason:** script-lua-viewport. What the simulation and the
  interrupts want of them is a `LuaSimAction`, and what they know comes in through `LuaScene`, `LuaNpcState` and arguments.
- **Item:** LuaInterrupts.TestedTypes, LuaNpc.GetParam and GetThinkParam, LuaSituation.OtherChoice **Reason:** They are
  `goal.interrupt_types`, `banks.primary.get("NpcParam")` and `None` here.
- **Item:** The cache of LuaData.UsersOf, with RefreshUsers **Reason:** `users_of` reads the rows as they are now. It is asked when
  a character is chosen, not in every frame.

## C# bugs

- **Where:** LuaSituation.SceneValue and CallHelper **Problem:** SceneValue starts a run that isn't marked as foreign, also for a
  call inside a function of aicommon. The arguments of that call are then looked up as inputs by their place in the goal's script,
  not in aicommon's. That gives the text of something else, or an ArgumentOutOfRangeException when the goal's script has fewer
  tokens. Nothing in the Lua Editor catches that. **Handled by:** The text of something else is kept. A place the
  goal's script doesn't have gives an empty text, which is no input.
- **Where:** LuaSituation.Eval, the SetCoolTime case **Problem:** The same for a SetCoolTime in a function of aicommon: it doesn't
  ask run.Foreign, as the cases around it do. **Handled by:** The same.
- **Where:** LuaSituation.Eval and SceneValue **Problem:** A helper that can't be decided is run twice, as a call of its caller and
  then again by SceneValue, which counts the depth from 0 again. So each level of a chain of helpers doubles the time, and the
  limit of 4 levels doesn't hold: 14 levels took 0.14 s here, 18 took 3 s and 24 took 27 s. **Handled by:** The same answers, with an
  end to the work.
- **Where:** LuaSituation.PlanFunction, RunInterrupt **Problem:** Functions that each call the next one N times are followed N^5
  times. **Handled by:** An end to the work.
- **Where:** LuaSituation.Eval and Binary, LuaSyntaxExtensions.Calls **Problem:** They recurse with the script's nesting, and a sum
  counts as nesting. 1,000 terms work here, 2,000 end the program with a stack overflow in Eval. (Nested `if`s end it in LuaParser,
  between 3,000 and 5,000 levels.) **Handled by:** Loops, or an end to the depth.
- **Where:** LuaBattleGoal.Read **Problem:** `acts[2.5] = …` is act 2 and takes the place of the real one, and `acts[1e10]` is some
  act as well: the key is cast to an int. **Handled by:** Same, with .NET's casts.
- **Where:** LuaSimulation.Start **Problem:** Started while it runs, it still shows the last act as the one that plays.
  **Handled by:** Same.

## Deliberate differences

- A run ends after 2,000,000 steps (statements, values, and the length of the texts it looks at) or at 250 levels. Lua's own compiler
  allows 200. The terms of a sum or of `and` and `or` aren't levels, nor are the branches of an `elseif` chain: 1,000 of each give what the
  C# gives. 300 minus signs or `..` in a row don't: the C# still answers, and here the run is cut off. `evaluate` and
  `run_interrupt` say so in their last note, `LuaSimMessage::TooMuch`. `plan_act` and `plan_function` give the steps found until then.
  An Activate with 100,000 conditions isn't cut off. `LuaSituation::new` reads the values of the script's own locals under the same
  limits, and nothing says so when it is cut off there. The answers `update` asks the scene for in a cycle share one such limit.
- At most 200,000 uses of SpEffects are listed for a goal, and a local's uses are noted on at most 200,000 inputs.
- `LuaSimMessage::TooMuch` has the key `LUA_Situation_Too_Much`, which the C#'s texts don't have. It needs a text in
  `assets/Localization` when the editor is ported. In English: "The script does too much to be followed to its end".
- Why a script has no battle goal is an error (`LuaNoBattleGoal`), what fired an interrupt an enum (`LuaFiredBy`), and the source of an
  animation offset a message. In the C# these are texts.
- The scene and the character are arguments (`LuaWorld`) instead of properties. The simulation stops and no interrupt fires when there
  is no scene, where the C# asks Viewer.Self. See "For the packages on top" for what that wants of the caller.
- `LuaNpc` holds what the row said when it was read, and the ids of the rows. The C#'s refers to the rows, so it sees edits of the
  NpcThinkParam row at once; `think_param` does here, too. The rest is read once in both.
- A param field that doesn't fit an int counts as 0, where the C# throws an OverflowException.
- Nodes are ids, and texts are spans: `goal.text(span)` gives the source.

## Api

```
LuaBattleGoal::read(&Arc<LuaParseResult>, table: Option<&str>) -> Result<LuaBattleGoal, LuaNoBattleGoal>
LuaBattleGoal { script, goal_name, activate, weight_table, function_table, activate_line, interrupt_line, after_function,
    after_function_line, after_function_node, interrupt, functions, observed_sp_effects, interrupt_types, interrupt_sp_effects,
    acts: BTreeMap<i32, LuaAct>, rows: Vec<LuaWeightRow>, sp_effects, table, tables, kind: LuaGoalKind, odds_chain, odds_terms }
    path(&row) -> Vec<String>  text(span) -> &str  replace_literal(&literal, value) -> String
LuaAct { id, function, register_line, function_line, function_node, odds_clause, odds_term, cooldowns, sub_goals }
    animation_candidates() -> Vec<(i64, Option<LuaSpan>)>

LuaLibrary { constants, functions }  add(&Arc<LuaParseResult>, is_complete)       // aicommon's scripts, in order
LuaSituation::new(Arc<LuaBattleGoal>, Arc<LuaLibrary>)
    live  goal()  inputs()  inputs_mut()  indexed_set_by_script()
    evaluate(&LuaWorld) -> LuaSituationResult { weights, assigned_literals, notes, last_weight_line }  percentages()
    plan_act(&world, act, target_distance) -> Vec<LuaActStep>
    plan_function(&world, Option<ExprId>, target_distance, odds_act) -> Vec<LuaActStep>
    run_interrupt(&world, kind, sp_effect, target_distance) -> LuaInterruptResult
    scene_value(&world, query) / npc_value(&world, query) -> Option<LuaAnswer>
    keep_values_of(&earlier)                                                      // the values of the inputs, after an edit
LuaSituationInput { key, label, detail, line, kind: LuaInputKind, number, boolean, choice, choices, scene_query, npc_query, from_npc, … }
trait LuaScene { distance, target_angle_from_self, self_angle_from_target }
trait LuaNpcState { map_hit_radius, has_sp_effect, think_param, target_has_sp_effect, is_target_guarding, team_role }
LuaWorld { scene: Option<&dyn LuaScene>, npc: Option<&dyn LuaNpcState> }

LuaSimulation::default()
    start(&mut situation)  stop(&mut situation)  interrupted(with_steps)  -> Vec<LuaSimAction>
    update(seconds, &mut situation, &world, are_effects_ready, &mut dyn LuaRandom) -> Vec<LuaSimAction>
    clip_started(animation)  finished()  apply_live(&mut situation, &world)  is_running()  current()  history()
enum LuaSimAction { HoldWhenDone(bool), Idle, Stop, Play(Vec<LuaActStep>), Status(Option<LuaSimMessage>) }
trait LuaRandom { next() -> f64 }                                                 // 0 to just under 1; any FnMut() -> f64 is one
LuaInterrupts::default()
    sp_effect_activated(id)  target_sp_effect_activated(id)  forget_activated()  clear()  history()  version()
    update(…) / fire((kind, sp_effect), fired_by, …) -> Vec<LuaSimAction>

LuaNpc::read(&ParamBanks, row, &characters, goal) -> Option<LuaNpc>
    { row, label, character, animation_offsets, behavior_variation, think_row, resident_sp_effects, map_hit_radius, masks, source, turn_velocity }
    character_of(row_id, &characters)  has_resident_sp_effect(id)  think_param(&banks, field)  candidates(animation)
    rows_for_goal(&banks, goal, character, &characters) -> Vec<u32>
LuaNpcRows { npc, banks }: LuaNpcState                                            // what the rows alone say
users_of(&banks, goal) -> Vec<(i32, String)>  read_field(&banks, row, field) -> Option<f64>
format_input(f64)  format_number(f64)  looks_like_constant(name)
LuaSimMessage, LuaNoBattleGoal, LuaFiredBy: key(), and arguments() for those that have some
```

### For the packages on top

- The commands they will need. script-lua-editor: read the goal of a script (its tables, acts, rows, inputs), evaluate it for
  values of the inputs (weights, chances, assigned literals, notes), plan an act for a distance, and change a weight literal.
  script-lua-viewport: the NpcParam rows for a goal and what one says, start and stop the simulation, fire an interrupt, and the state
  that changes with the frames (the act that plays, the live inputs, both histories, the status), which is an event or a stream.
- The order of a frame in LuaViewer.Update: the simulation, the player, the character's TAE, the interrupts. The generator's fights
  call them one at a time, so nothing here depends on it.
- The player has to say `clip_started` for each clip as it starts, and `finished` once when the steps are done, also when they were
  those of an Interrupt. `Play` replaces what plays. Its steps can have some of the kind `Other`, which the C#'s player skips.
- `are_effects_ready` is LuaTimeAct's answer, true when the effects of the TAE are turned off.
- LuaBattleView evaluates again only when something it lists has changed, and plans an act when its row is drawn. A run can take a
  fraction of a second for a script made for it, so that is worth keeping.
- After an edit, `keep_values_of` gives a new situation the values of the last one's inputs, as LuaBattleView.Rebuild does.
- LuaBattleView gives its situation the viewer as the scene also when it shows no character. So pass a scene to `evaluate`, `plan_act`
  and `scene_value` always, but none to the `update` of the simulation and the interrupts, and to `fire`, while there is no character.
- None of the types implement serde's traits.

## Changed existing

- sb-lua: `lua_lang::chars::starts_with_culture` is public. PlanAct uses .NET's culture-sensitive StartsWith on goal names. In a commit
  of its own.

Left to the integrator, as these files aren't this package's: `sb-lua` and `ed-lua` in the workspace's dependencies (`ed-lua` uses
sb-lua by its path), the row for ed-lua in `README.md`, and the line in `headless::register` once there is a `register`.

## New dependencies

None new to the workspace. ed-lua uses ed-param, sb-lua, sb-params, indexmap and thiserror, and for its tests sb-contract, sb-edit,
sb-project, sb-settings, serde and serde_json.

## Tests

`cargo test -p ed-lua --locked`: 27 passed, 9 in `tests/sim.rs`, 10 in `tests/sim_hostile.rs` and 8 in `tests/sim_npc.rs`.
`cargo test -p sb-lua --locked` still passes (20). `cargo clippy -p ed-lua -p sb-lua --all-targets --locked -- -D warnings` and
`cargo fmt --all --check` are clean.

Fixtures (485 KB, from `parity-app/Generators/ScriptLuaSim.cs`; a second run gave the same bytes):

- `goals.json`: 62 cases of 29 written scripts (3 of them twice) and 30 short random ones, with everything the C# says about each: the
  goal with its acts, rows and SpEffects, the inputs, and for a few random situations the weights, chances, notes, answers of the
  scene and the character, the plan of every act and an interrupt. Both programs pick the inputs, scenes and characters with the same
  small random number generator. Two of the scripts end with the exception named under "C# bugs"; they are compared up to there.
- `fights.json`: 22 fights with 748 frames: what the random numbers, the scene and the player did, and what the simulation, the interrupts
  and the player were then.
- `numbers.json`: 340 numbers in both formats, and 29 names for `looks_like_constant`.
- `npc_*.json`: a project of DES, DS1R, BB, DS3, SDT, ER and AC6 each, with 15 NpcParam, 9 NpcThinkParam and 4 SpEffectParam rows, and
  what LuaNpc says of each row for three goals, the rows and users of six goals, and fields as numbers. The C# loads the file with its param
  bank in a project in a temporary folder, the Rust with ed-param.

`sim_hostile.rs` has 30 ways of nesting, up to 9,000 levels, chains of 100,000 parts, helpers and functions that call the next one 10 to
200 times over, tables that double with each statement, long names and texts, 100,000 conditions, and numbers out of every range, all
on a thread with 512 KB of stack. The tests take 4 to 11 s here.

Of 134 small changes made to the code one at a time, 129 made a test fail. From reading them, the other 5 change nothing that can be
seen. At first about 50 went unnoticed; 8 of the 29 written scripts were added for those. The tests had more gaps than that says: of 45
other changes the check made, 17 went unnoticed. 4 scripts and a test were added for them.

Compared outside the repository, with the generator's own code writing what the C# says, and the Rust built from the committed code: no
difference in

- 40,000 random scripts, 35,988 of them with a battle goal: 2.6 million lines. A third are damaged copies of the written ones or of other
  random ones, and a quarter come with a damaged aicommon. 284 end with an exception in the C# and are compared up to there.
- 2,779 fights of 200 frames each, with 53,641 interrupts. 29 more ended with an exception in the C# and were left out.
- 300,000 numbers in both formats, and `looks_like_constant` for 16 names with each character
- 130,000 more scripts, 5,577 more fights and 1,000,000 more numbers with earlier builds, some of them before the last changes to the code
  and the samples

A run that is cut off takes up to 0.3 s in the debug profile here, a random script with all its questions at most 0.04 s.

## Unverified

- No script of a game was read: there are none here. The samples follow what the C#'s comments say of the games' scripts, with names
  and contents made up for them.
- What of the C# couldn't be run: a viewer with a window, so no character, clip or TAE was ever loaded. The fights ran with
  a LuaViewer, LuaActPlayer and LuaTimeAct made without their constructors, and with a character that never finishes loading. The end of
  a clip and the SpEffects were set off by hand. First Person Mode wasn't run, so `LuaFiredBy::Player` was only read.
- The rows of DS2, NR, DS1 (the first version), DB and DB_NT weren't tried. The fields are looked up by name, not by game.
- A script that makes the C# hang or overflow its stack has no C# result to compare with.
- The stack: the tests have 512 KB for everything, on Linux in the workspace's debug profile. It never ran on Windows.
