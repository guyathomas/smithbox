# Check: visual-fx-runtime, part 1

What the agent that checked it reported. No place was found where the simulation differs from C#, other than those the author names and the last digits.

## Found and fixed

- **Where:** effect.rs, `add_forces` **Problem:** Each particle with a force makes one, and each force is worked out for each particle that forces move. A file with 8,700 such particles took 5 to 7 seconds for each update, in C# too. **Fix:** `FxRuntimeContext::max_forces` (256): the first ones act, and `FxCounts::force_cap_hits` counts the others. The slowest update of the same damaged files now takes less than half a second. Test: many_forces_stop_at_the_limit.
- **Where:** effect.rs, `update` **Problem:** An infinite step made the time infinite for good. **Fix:** It does nothing, as for NaN. Test: times_that_make_no_sense_do_nothing.
- **Where:** emit.rs, `spread` **Problem:** The angles of all spreads and two directions were worked out for each particle, also for a config without a spread. **Fix:** Only what the spread needs. The numbers stay the same.
- **Where:** node.rs and definition.rs **Problem:** Three things made no difference: whether a node had a matrix before (it has no particles until then), a seed of 0 (the random numbers never give one), and a negative state in a map. **Fix:** They are gone.
- **Where:** numerics.rs **Problem:** It had its own vectors and matrix. **Fix:** The types are now those of sb-io, also in the interface of the module. What is left are C#'s `Math.Min` and `Math.Max`, shorthands, and products without fused multiply-adds, because those of sb-io made the models of 20,000 particles take 20 ms instead of 4 and the forces on them 6 ms instead of 3. The matrices of nodes are made with the functions of sb-io.
- **Where:** tests and VisualFxRuntime.cs **Problem:** 780 changes to the code were run, one at a time: 144 by hand and 636 made by a script. 135 of them passed every test. Not covered were: the order of a crossed trail's strips, lines with a negative length, falling and very slow particles, trails and models of particles that only gravity moves, particles right under the camera or infinitely far away, equal distances and times in emitters and conditions, forces that fade, effects that are terminated twice, more thresholds than levels of detail, actions of a node beside those of its config, limits of GPU emissions, how GPU particles grow, sizes and radii of 0, colours that are too bright or NaN, an external factor with fewer components than its value, whether places in the list of nodes are used again, and most defaults of values that are missing. **Fix:** New effects `edges` and `fading`, a `bare` one for each game that has every action without a value, `missing` for the older formats, four more tests, and more cases in `looks`, numbers.json and particles_fade_with_the_distance. What still isn't caught is under "Found and left".
- **Where:** tests, snapshot.rs **Problem:** The tolerance of 1e-4 hid changes to one of many particles. **Fix:** 2e-5 for single numbers and 2e-6 for totals, which have two more digits now. The direction of a trail's points needs no tolerance of its own any more.
- **Where:** fixtures **Problem:** They were 1.2 MB. **Fix:** 0.95 MB with the new effects. The numbers of particles after each step are a hash in most runs, and rows of the strange runs, of DS3's copies of ER's runs and of most random effects have one total. Exact values and most definitions are hashes too. There are 159 strange runs instead of 299, and forces are compared at 8 places instead of 12.

## Found and left

- A trail has up to 1,000 points of 44 bytes for each of up to 20,000 particles, so a damaged file can use almost 900 MB after half a minute. C# has the same limits.
- GPU systems don't count towards the limit of particles, so 4,000 nodes with a system each can have 16 million particles. C# is the same, and the report of the author says so.
- `simulate_to` takes as many steps as it needs, so a time of hours with a step of 1/30 takes long. Whoever asks for it has to limit the time.
- The random turns of GPU particles are 8 to 9 % slower with sb-io's rotation, which is 0.05 ms for 20,000 particles.
- The run of changes made by a script was cut short to wrap up. It has 979 places: all of the first half were tried and 173 of the 490 of the second half, which are value.rs, emit.rs, node.rs, particle.rs and the start of effect.rs. The other 317 were not tried: every second place from effect.rs on.
- 59 changes were still not caught when last tried. 25 make no difference, such as `continue` for `break` where the loop ends anyway. 31 are the defaults that readers give for a field (`values.int("texture", 0)` and so on). They only count for a name that the layout doesn't have, and were compared with C# by reading. The last three are `is_quad` in the default of `FxLineDef`, the direction that a model takes if its node has no Y axis, and a trail whose end fades over 1 % by default, which is shorter than its last piece. Most of the 59 were last tried before the tolerances became smaller.

## Checked and right

- Each C# file line by line beside the Rust, with FxBillboardRenderer.cs's fading.
- The interface has all that `FxPreviewRuntime`, `FxCuePlayer`, `FxPreload`, `MapEffectPlayback`, the renderers, the viewport window and the debug shapes read of an effect, and all that FfxEffectDefBuilder.cs sets. `FxRuntimeContext` has a private field, so it is made with `default()` and then changed.
- The node count that C# gets wrong when emitted nodes go is as the author says.
- The author's report was right but for what is now corrected in it.

Beyond the crate's own tests, a scratch copy of the generator ran with eight seeds:

- 200 to 300 random effects for each, with random orders of steps, restarts, motion, external values, limits, winds, cameras, hidden nodes and terminations of up to many seconds: about 2,700 runs for each of six seeds.
- For the two others, effects that are stranger than an editor makes them: several configs for a node, slots that are used twice, nodes that are six deep, actions of nodes, conditions with every operator and operand, and proxies with configs and children: about 1,770 runs each.
- 3,000 to 4,000 runs with NaN, infinite or huge numbers for each.

These ran before the new tests and the last simplifications of node.rs and definition.rs, after which only the runs of the crate were compared. All but a few for each seed were the same. In those, an emitter was right at its threshold or a turbulence made much of the last digit. With fused multiply-adds instead of the module's own products, they were the same too. Two more had a wrong node count in C#.

Damaged input: about 40,000 runs of effects with parts removed, repeated or changed at random and with NaN or infinite motion, external values, cameras and steps, half of them with checks for overflows, and 5,700 files with damaged bytes. Apart from the slow forces above, none was slow, and there was no panic.

Speed before and after, for 20,000 particles in a release build (the fastest of many updates, in ms): updating particles that forces move 2.9 and 2.4, updating 3,900 nodes 2.2 and 2.0, evaluating models 4.2 and 4.1, evaluating billboards 2.3 and 2.3. The others are within 4 %, but for the random turns above.

## Not verified

- No real game file was available.
- Only a renderer can show if the rows that are compared are also drawn as in C#.
- Tested on Linux x64 only.
