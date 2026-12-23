# Layers of a behavior graph (havok-pose-layers)

Crate `sb-clip`, module `pose_layers`. In the C# program: `HavokBehaviorPoseLayers.cs`, and `GetValue` of `HavokBehaviorSymbols.cs`.

## What it gives

A character's behavior file plays more than the clip of the current animation: a breathing layer, a hand grip, a lean. For an animation, `BehaviorPoseGraph::build` gives a `BehaviorLayerPlan`:

- `path`: the named nodes from the root to the animation's clip, for display.
- `layers`: every clip that plays beside it, in the order they apply in, each with its animation, label, weight, bone mask, whether it loops, and whether it lies under the animation.
- `variables`: the variables that set those weights and choices, with the values they had.

Only hk_2014 (Bloodborne, Dark Souls 2 Scholar, Dark Souls 3), hk_2016 (Sekiro) and hk_2018 (Elden Ring, Nightreign, Duskbloods and its network test) have behavior classes. Other files give a graph that plays nothing.

The approximations are listed at the top of the module. They are those of the C# program.

## How to use it

```rust
let graph = BehaviorPoseGraph::new(&document, "c0000.hkx");
let mut overrides = VariableOverrides::default();
overrides.set("LeanWeight", 0.5);
if let Some(plan) = graph.build("a000_000000", &overrides) {
    // Look up each layer's clip by layer.animation_name, and play it at layer.effective_weight(is_additive)
}
```

- `new` copies what it needs, so the document can be dropped. Make the graph once per file, away from the UI thread, and again after an edit of the document.
- `build` is cheap enough for every change of a slider.
- `plays` tells whether the file has a clip of an animation at all. `build` gives None if the graph doesn't reach that clip.
- The caller finds the clips, skips layers whose effective weight is 0 or less, and picks each layer's time. In the C# program Time Act does that (`TimeActBehaviorLayers.cs`).

## Speed

A made-up file of 97,570 objects (35 MB), release build, on a shared machine:

| | Rust | C# |
| --- | --- | --- |
| Reading the file | 300 ms | 1.3 to 2.3 s |
| `new` | 90 to 150 ms | 22 to 32 ms |
| `build`, clip at the end of the graph | 20 to 50 µs | 65 to 153 ms |
| `build`, clip at the start | 5 µs | under 1 ms |

`new` does the search for all clips at once, which the C# program does again in each `Build`. With 300,000 objects `new` took 440 ms, and `build` 2 ms for 30 layers over state machines of 2,000 states.

## Differences from the C# program

- An empty entry in a layer generator or blender beside the path is skipped. The C# program throws there.
- A plan ends after 64 MB of work, about 200,000 nodes, with the layers found so far. Without a limit, a graph whose nodes share children or lead back to themselves can take for ever. Of 1,200 random graphs one reached the limit: a cyclic one with up to 68,518 layers.
- The graph is a copy. The C# program reads the live objects, so there an edit shows at once.
- Names compare without case as .NET does it, but 83 characters of Unicode differ (Greek letters with iota subscript, very new scripts). File names in Shift-JIS or Latin-1 can't hold them.
- A tagfile whose nodes lead back to themselves is a cycle here. The C# reader gives null for a pointer back to an object that it is still reading.
- Variables sort by the ICU library's tables, which .NET takes from the system. A few kanji (彪, 鵤) have another place in some versions.

## Kept from the C# program

- Initial values pass through a float, so a real variable of 0.4 starts as 0.39999962.
- In hk_2014, a layer has its weight, on-by-default flag and event itself. They are not read: such a layer plays at weight 1, unless a variable is bound to `blendingControlData/weight`.
- A variable bound with type 1 (a character property) is not known, so the member's own value counts.

## Tests

`parity-app/Generators/HavokPoseLayers.cs` makes the graphs from the generated classes and records the C# plans: one graph for each of six games, and four for deep, cyclic and spread out ones and for bindings. The cyclic one is a packfile, because of the C# tagfile reader.

Beyond the stored files, 34,764 plans of the 1,200 random graphs were compared once, with odd names, NaN and infinite weights. All were equal except those of the one graph above. The check compared 295,000 more calls of `Build`, see [havok-pose-layers-check.md](havok-pose-layers-check.md).

## Not verified

- No behavior file of a game was read. To check with real ones: that the plans match those of the C# program, that none reaches the limit, and the times above.
- Whether the approximations look right on a character needs the game and the viewer.
