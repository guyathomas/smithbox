# Port: visual-fx-runtime, part 1

What the agent that wrote it reported. The builder that makes definitions of the older formats (DES, DS1, DS2 and BB) comes later.

## Crate

sb-fxmodel (module fx_runtime, and the private module numerics)

## Ported

- FxEffectDef.cs: definition.rs has the types, from_fxr.rs and read.rs make them from an FXR.
- FxValue.cs: value.rs (values and their modifiers) and random.rs (`FxRandom`, `Hash`, `Unit`, `Signed`).
- FxRuntime.cs: effect.rs (time, states, the order of updates), node.rs (nodes, proxies, levels of detail), emit.rs (emitters, shapes, spreads, node selection), particle.rs (movement and trails), view.rs (what can be read from outside) and context.rs (limits, counters and what the application provides).
- `StateLogic`: states.rs has the states of FXRs and, as data, those of the older formats.
- FxForces.cs: forces.rs.
- FxBillboard.cs: billboard.rs. FxAppearances.cs: trail.rs (tracers and lines), model.rs and light.rs. FxLensFlare.cs: flare.rs, with light shafts. FxGpuParticles.cs: gpu_def.rs and gpu_system.rs.
- `FxViewDistances::fade` is from FxBillboardRenderer.cs, as billboards and GPU particles need the same.
- numerics.rs: what `sb_io::numerics` doesn't have of C#'s `Math`, and its products of vectors and matrices without fused multiply-adds, which are faster.

## Not ported

- **Item:** FfxEffectDefBuilder.cs **Reason:** Another agent does it next. The types hold all that it makes, and three effects made by hand as it makes them are compared with C#.
- **Item:** `FxPreviewRuntime` and the renderers **Reason:** They belong to the viewport. What they read of an effect is public.
- **Item:** `EmissionTime` of an emitted node **Reason:** Nothing reads it.
- **Item:** The schema's view and the action that a definition kept **Reason:** Definitions have the `ItemId` of the action, and the values that the renderers read from it.

## C# bugs

- **Where:** FxRuntime.cs, nodes that an emitter made **Problem:** When such a node is gone, it is taken off `NodeCount`, but not the nodes below it or in its proxy. After some time the count reaches 4,000 and all emitters of nodes stop for good. **Handled by:** Everything below it is taken off. A test runs such an effect for 100 seconds. Runs in which C# has a wrong count are left out of the comparison.
- **Where:** FxRuntime.cs, `SimulateTo` **Problem:** It never ends for a step that is 0 or negative, for one so small that the time stays the same, or for an infinite time. **Handled by:** The first three go to the time in one step, and the last does nothing.
- **Where:** FxRuntime.cs, `EmitBatch` **Problem:** The number of particles in a file isn't checked, so a damaged one of 3e9 draws random numbers for minutes in each update. **Handled by:** Particles over the limit are only counted, which gives the same numbers. Emitters of nodes stop after 100,000 tries in an update.
- **Where:** FxRuntime.cs, `Update` **Problem:** After an update by NaN or infinite seconds, the time stays NaN or infinite for good. **Handled by:** It does nothing.
- **Where:** FxRuntime.cs, `GatherForces`, and FxForces.cs **Problem:** Each particle of a config with a force makes a force of its own, and each of these is worked out for each particle that forces move. A file with 8,700 such particles took 5 to 7 seconds for each update. **Handled by:** At most `max_forces` (256) act at a time, the first ones. `FxCounts::force_cap_hits` has the number of the others.
- **Where:** FxValue.cs, external values **Problem:** A factor with 2 or 3 components for a value with more multiplies the others by what was left in a buffer by an earlier evaluation. **Handled by:** Those components stay as they are.
- **Where:** FxAppearances.cs, `FxModelDef` **Problem:** A model of an older format, which has no FXR action, throws if its orientation is 3 or if it has no list of angular speeds. **Handled by:** `FxModelKind::Older` and speeds that can be missing.
- **Where:** FxGpuParticles.cs, `Dropped` **Problem:** The int overflows for damaged files. **Handled by:** A u64.
- **Where:** FxrActionView.cs, `GetValue` **Problem:** Int fields go through a float, so IDs over 16,777,216 lose their last digits, such as those of textures and models. **Handled by:** sb-fx already reads them exactly.
- **Where:** FxLensFlare.cs, a layer with a uniform scale **Problem:** Its random size changes only the width if the file has no variation of the height. **Handled by:** Kept as in C#, as it is seen.
- **Where:** FxRuntime.cs, the limit of particles **Problem:** Those of GPU systems don't count, although each system can have 4,000. **Handled by:** Kept as in C#.

## Deliberate differences

- An effect has its nodes in one list, by index, and is updated without recursion, except from a proxy to its effect, which the depth limit bounds. Nothing refers back to its owner: `FxNodeRef` and `FxParticleOutput` bring the effect, the node and the particle together when something is read.
- What were delegates is the trait `FxHost`. `()` implements it for effects that need nothing.
- `IsHidden` is a closure that also gets the definition the `ItemId` belongs to, as a proxy's effect has ids of its own.
- An appearance is an enum, where C# has a class with ten fields of which one is set. What isn't drawn is `None`, where C# has an instance with some values or false.
- What is done for each node or particle has no fused multiply-adds, so the last digits differ from C#. That, and the 6 to 8 digits in the fixtures, are the reasons for the tolerances below.
- The states of the older formats are data instead of a closure, with one kind of condition for all that their builder needs.

## Api

use sb_fxmodel::fx_model::{ItemId, ItemIds, NodeIds}; use sb_fxmodel::fx_runtime::*; The vectors and matrices are those of sb-io.

```rust
let ids = NodeIds::new(&fxr.root, &mut item_ids);
let def = Arc::new(FxEffectDef::from_fxr(&schema, game, &fxr, &ids));
let mut context = FxRuntimeContext::default();          // camera_position, forces.wind, limits, counts
let mut effect = FxEffectInstance::new(def, seed, &mut context);
effect.update(1.0 / 30.0, &mut context, &mut host);     // host: FxHost, or &mut ()
effect.simulate_to(2.0, 1.0 / 30.0, &mut context, &mut host);
```

- To go back in time, make a new instance with a new context and simulate to the time. An old context would keep counting the old nodes.
- `FxHost`: `effect(&mut self, id)` for proxies, `external(&self, id)` and `motion(&self, time)`. All three have defaults.
- `FxEffectInstance`: `terminate`, `set_world`, `time`, `state`, `is_finished` and so on, `nodes()`, `visible_nodes(is_hidden)`, `visible_particles(is_hidden)`. Both visible lists leave out other levels of detail.
- `FxParticleOutput { node, particle, position }`: `node.config().appearances` has the definitions, and each has an `evaluate` (`segments` for a tracer) that takes it and the host and gives what is drawn, or None.
- GPU particles: `node.gpu_systems()` gives the appearance and its `FxGpuSystem`, with `particles()`, `color_of` and `frame_of`.
- For the builder of the older formats: all definitions have public fields, and all but `FxEffectDef`, `FxAppearanceDef` and `FxLensFlareLayer` have `Default`. `FxValue::constant` and `FxValue::from_curve` make values. `FxStateLogic::Exits` takes states with an `FxCondition` tree for each exit, where what a preview doesn't have is a constant, and `FxStateLogic::UntilChildrenEnd` is for a file with several roots, whose parts are `FxProxyTarget::Inline`. `FxConfigDef::emission_time` and `FxEffectDef::unmapped` are only for these formats.

## Changed existing

- sb-fxmodel/src/lib.rs has one more line, `mod numerics;`. Nothing else outside of the module. Cargo.lock is as it was.

## New dependencies

- None.

## Tests

cargo fmt --all --check, clippy -p sb-fxmodel --all-targets -D warnings and cargo test -p sb-fxmodel are clean: 22 tests, all pass. The numbers here are those after the check in fx-runtime-check.md.

- **Exact, by bits:** random numbers, hashes, noise, wandering numbers, and 28 billboards with every kind of curve and modifier at six moments each.
- **Shapes:** the place and direction of each particle for every shape, spread and direction, within 1e-6.
- **Forces:** each kind in each volume at 8 places, within 5e-6, or more for a noise scale below 1, which makes the rounding of the position larger.
- **Definitions:** the plain numbers of 65 effects that the simulation and the renderers read, and which values each config has: in full for some effects, and as a hash for each config of the others. The values themselves are compared by the runs.
- **Runs:** effects made for each emitter, movement, termination, proxy, force, state, level of detail and appearance, and 40 random ones, in DS3, SDT, ER, AC6 and NR. After each step the state and the numbers of nodes and particles are the same. After some steps, all nodes, particles, trails, forces and what the renderers get are compared: the first of each kind and the sum of all, within 2e-5, or in the shorter runs one total for each kind, within 2e-6. Five effects have every action of a game without a value, and one has what lies right at a limit. Among them are restarts, other steps, hidden nodes, motion, wind, limits, missing proxies and one that starts itself.
- **Strange values:** 159 runs of the same effects with NaN, infinite, negative or huge numbers in their files. While it was written, 11,907 such runs were compared once: 11,901 were the same, and the other 6 had a turbulence with a noise scale near 0, where the last digit of a position decides.
- **Older formats:** four effects made by hand, and each condition.
- **Only in Rust:** huge numbers of emissions, steps that make no sense, many forces, 500 nodes inside each other, and 390 files with parts removed, repeated or changed at random. About 22,000 such files were run once.
- Lines of the code were changed on purpose, one at a time, to see a test fail. fx-runtime-check.md says which changes no test sees.
- **Large numbers:** in a row with a number over 100,000, the others are only checked for being finite, as they can be what is left of two large ones.
- **Speed:** measured before the check, whose report compares before and after: in a release build on this machine, with other work running, an update of 19,600 particles in one node took 1.3 ms with constant values and 1.9 ms with curves (median of 100, at most 3.3 ms). Evaluating their billboards took 2.9 and 5.8 ms (at most 10.2 ms). `FxrCurve::evaluate` of sb-fx makes a new list for each result, which is probably most of the difference (it was not measured). One that writes to a given place would help if it is ever needed.

The fixtures are 0.95 MB of the crate's 2 MB.

## Unverified

- No real game files were available. All effects were made up with the C# library.
- Whether it looks as in the games, or as in the C# app, as nothing was drawn.
- The condition trees and definitions of the older formats, until their builder is there.
- Long runs: they were compared for less than 5 seconds. Rounding can grow in longer ones, for example with turbulence.
- Only built and tested on Linux x64, not for WASM. The module uses no clock, no threads and no global state.
