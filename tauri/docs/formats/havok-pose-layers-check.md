# Check: havok-pose-layers

What the agent that checked it reported.

## Found and fixed

- **Where:** crates/sb-clip/src/pose_layers.rs, LayerWalk::collect_beside **Problem:** Once the work limit was reached, the label of every further layer beside the path was still copied. 200,000 entries that share one layer with a name of 4 MB took 54 s. The C# doesn't copy names there. The walk now stops. New test: long_names_end.
- **Where:** same file, LayerWalk::collect **Problem:** Nodes beyond the greatest depth weren't counted as work, though a label had been made for each. The same 200,000 children, 96 nodes down, took 126 s. They count now. New test: long_names_end, its second graph.
- **Where:** same file, BehaviorPoseGraph::new **Problem:** Every node looked through its own set of bindings, also when many nodes share one. 30,000 nodes with one set of 200,000 bindings took 161 s. Each set is now looked through once for a member. New test: shared_bindings_end.
- **Where:** same file, BehaviorPoseGraph::label **Problem:** It looked for a name of the layer or the blender's child itself. Neither class has one in any registry, so that part never did anything. Removed.
- **Where:** same file, docs of BehaviorPoseGraph::build **Problem:** They didn't say that a plan can end early. They do now.
- **Where:** tests/pose_layers.rs **Problem:** Changing the Rust on purpose showed what no test noticed: the weight of additive layers, the variable of a waiting layer, the order of names that sort as equal, `ß` and `SS`, `ı` and `ſ` in overrides, and state ids beyond 24 bits. The new fixture `bindings` from the C# covers all but the first, which every fixture covers now. It also covers one set of bindings for several kinds of node.
- **Where:** docs/formats/havok-pose-layers.md **Problem:** Two differences were missing: cycles in tagfiles, and the order of a few kanji. The time of `new` was the best case.

## Found and left

- A plan that reaches the work limit isn't marked as such. The caller can't tell it from a whole one. No graph of a game should come near: 30 layers over state machines of 2,000 states take less than 1% of it.
- The order of variables with kanji depends on the version of the ICU library. 16 of 2,786 plans with 400 odd names each differed, all by the place of 彪 or 鵤. .NET takes ICU from the system, so the C# program differs between machines as well.
- A tagfile with a cycle: the C# reader cuts it, Rust keeps it, so the plans can differ. This was not compared.
- In hk_2014 a layer's own weight, on-by-default flag and event are not read, as in the C#. Its comment says that every SDK works alike, so this is likely a fault there. Dark Souls 3 and Bloodborne layers play at weight 1 because of it.
- `new` takes about four times as long as the C# constructor. It does the search that the C# repeats in each `Build`, and runs once for a file, away from the UI thread.
- The fixtures are 1.08 MB, a little over the size asked for.

## Checked and right

- The C# class was read beside the Rust line by line. No difference in order, conditions, defaults, casts or the order of the products.
- Every field the Rust reads was looked up in the registry of all 13 games. DS2S, BB, DS3, SDT, ER, NR, DB_NT and DB have the behavior classes, with each field there, serialized and of the expected type, except for `blendingControlData` in hk_2014. DES, DS1, DS1R, DS2 and AC6 have none of them, so there is no 32-bit or big-endian behavior file to test.
- No generator class has two of the fields that the walk follows, and none of these holds records, so nothing is passed over. `hkbRadialSelectorGenerator` keeps its generators in records of another field, which the C# doesn't follow either.
- Scratch comparison with the C# for the eight games: about 295,000 calls of `Build`, half of them for clips that the graph doesn't reach, with 880,000 layers and 457,000 variables. The graphs had every generator class the files can hold, random values in every field, shared nodes, layers and bindings, cycles, several graphs and lists of variables in any order, chains around the depth limit, and names in Latin-1 and Shift-JIS. Three of four files were damaged in up to 5 places, of which about half could still be read. The only differences are the kanji above. About 207,000 of the calls were compared after the fixes.
- Where the C# throws on an empty entry, the Rust plan equals that of the C# for the same file without its empty entries.
- About 80 single changes to the Rust. All that change a result or remove a limit are caught now. The others have no effect, such as the order of the followed fields.
- Regenerating leaves the earlier fixtures byte-identical.
- Times: `build` takes 6 µs on average in the file of 97,570 objects, for 3,975 of its clips. In a made-up character with 300,000 objects, `new` takes 440 ms and `build` 2 ms.
- `Cargo.lock` gains only sb-clip. No new third-party package, so the notices stay as they are.
- What `TimeActBehaviorLayers.cs` needs is there. The behavior viewer of the C# doesn't use the plans, though docs/map-havok.md says so.

## Not verified

- No behavior file of a game was available.
- The C# reader runs out of memory or overflows its stack on some damaged files. Those were skipped, as were graphs on which the C# would take too long. For these, only the time of the Rust was checked.
- The comparison program is not in the repository.
- Tested on x64 Linux only.
