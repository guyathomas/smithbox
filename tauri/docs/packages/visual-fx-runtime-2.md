# visual-fx-runtime, part 2: previews of the effects of the older games

Crate `sb-fxmodel`, module `fx_runtime::from_older`. It turns an effect of Demon's Souls, Dark Souls 1 (both), Dark Souls 2 (both) or Bloodborne into the
definitions that part 1 plays ([fx-runtime.md](../formats/fx-runtime.md)). It has no window. C#: `Runtime/FfxEffectDefBuilder.cs` of the FX Editor.

## Where

- `FxEffectDef::from_effect(&FxEffect)` is the one entry for effects of all games. Those of the newer games go to `from_fxr`. The ids in the definitions are
  those of the model, so what is hidden or highlighted in the tree can be found.
- `from_older/mod.rs`: states, exits, calls and nodes. `action.rs`: the values of an action by their names. `config.rs`: emitters and movements.
  `appearance.rs`: billboards, tracers, lines, models, lights. `gpu.rs`: GPU particles.
- Choices that aren't certain are marked "(provisional)", as in C#. What an effect has that a preview doesn't show is counted in `FxEffectDef::unmapped`, with
  C#'s texts.

## Different on purpose

- A damaged effect can have calls that are in themselves. It gets at most 4,000 nodes and 40,000 lists, at most 64 inside each other, and
  "node limit" in `unmapped`.

## Compared with C#

Generator: `parity-app/Generators/VisualFxRuntimeOlder.cs`. All effects are made up from the schema, with random values:

- For each game an effect with every template, emitter, movement and appearance, those of Dark Souls 2 standing for both of its versions. For Bloodborne, an
  action with many layouts has the first, the middle and the last.
- An effect that goes through a state for each kind of condition, played for 30 seconds: how long it stays in each shows whether the condition holds.
- Smaller ones with random states, exits and nodes, some with several roots.

The same are all 1712 nodes with all their values (curves as a hash) and what isn't mapped, and in 13 runs the state and the numbers of nodes and particles
after each step. Effects that emit very many at once aren't run, as C# takes minutes for them.

Only in Rust: files with changed bytes, and calls in themselves. A larger set of the same kind, with 10,867 nodes, was
compared once and was the same too. With it, three lines were changed on purpose, one at a time, and each made the comparison fail.

The fixtures are packed with gzip, as they would be 1.7 MB otherwise. The crate has 1.93 MB of its 2 MB now.

## To check with real files

- Effects of Dark Souls 1, 2 and Bloodborne look in the preview as they do in the C# app. This needs the viewport (`visual-fx-viewport`).
