# renderer-resources

**Unfinished.** Every part has code, but only some of it is tested, nothing was compared with the C# by a fixture, and no second agent
has checked it. Module `resources` of `crates/sb-render`: loads models, textures, collision and navmeshes in the background and
keeps them while they are used. The C# is `Renderer/Resource Manager/` without `MeshProviderInspector.cs`, and
`Renderer/Resource Types/IResource.cs`.

## What is there

- `Resources` (`manager.rs`): one for each open project, with its threads and pools. Dropping it ends them.
- `Pool` (`pool.rs`, rules in `pool_state.rs`): finds resources by name, loads containers, single files and assets.
- `Handle`, `Use`, `Listener` (`handle.rs`, `slot.rs`): a name in a pool, whoever uses it, whoever is told.
- `Load`: a load that can be waited for. `LoadOptions`: which kinds and names, reload, access, connect collision.
- `Loaders`: other packages add their kinds with `Loaders::default().with(|bytes, &LoadContext| ...)`. The bytes come without DCX.
- `missing.rs`: where to look for textures that no loaded container had (`ResourceFallbacks.cs`).
- `budget.rs` (`LoadMemoryBudget.cs`), `progress.rs` (`ResourceLoadTracker.cs`), `texture_source.rs` (`TextureSourceReader.cs`),
  `classify.rs` (`ResourceClassifier.cs`).

## How it works

Threads: `resources read N` open containers, `resources parse N` (2 to 8) make resources, `resources deliver` puts them into the pools and calls the
listeners, `resources uploads` waits for the graphics card. Only `deliver` changes slots.

Why nothing should hang: only readers wait for the memory budget, and they hold none of it meanwhile. `Ticket`, `Share`, `Busy` and
`Finisher` give back what they hold when they are dropped, also after a panic. `Load::wait` returns false at once on these threads.
Dropping `Resources` waits at most 5 seconds.

Locks are taken in this order: `tried`, the state of a pool, then a slot, a queue or the tracker. Never call a callback, and never
drop a resource or a ticket, while one is held.

The end of an upload: wgpu frees the staging buffer of a finished submission only on another submit or a poll (wgpu-core 31.0.1,
`device/life.rs` `triage_submissions`, `device/queue.rs`, `device/resource.rs`), and `Queue::on_submitted_work_done` needs one too. So
when nobody draws, `uploads` submits nothing, takes the index, and polls with `Wait` in steps of 50 ms. From reading the source that
doesn't block the submits of others. It isn't measured.

## What is missing

1. A generator `parity-app/Generators/RendererResources.cs`, after the example of `RendererLocators.cs` (it needs no registration).
   Compare `ResourceClassifier`, `ResourcePool.Register` and `ShouldLoad`, the names and order of what comes out of made-up containers,
   the estimate of the progress, the profiles of the budget, and each rule for missing textures. Leave out the differences below.
2. Tests for what has none:
   - both kinds of navmesh, connect collision, loose files, files outside of the project, containers from memory, assets by descriptor
   - BND3, binders in binders, split binders and those with their data beside another binder
   - `release_priority`, a listener that sees a replacement, another number of readers while the program runs
   - of the rules for missing textures all but the one for assets (`aet`): loose TPFs of Dark Souls, characters, the name index, the
     textures of effects, four rounds, joined requests
   - the estimate of the progress, a card that is lost, a reader that waits longer than 30 seconds
3. The lints for Windows and macOS (`ci/check.sh` runs them), 50 repeats of the tests with threads, also on a busy machine, and
   deliberate mistakes in the code that a test must notice.
4. A second agent that compares it with the C# and tries to break it.

What is tested (`tests/resources.rs`, 15 tests): order and priority, joining, some names only, reload, unloading while loading, damaged
entries, a loader that panics, entries larger than the budget with nobody drawing, closing in the middle of a load, listeners,
the rule for assets, a session with categories, reading a texture again from a TPF in a BND4, and a load while another thread draws.
The longest frame was 9 and 26 ms in two runs with 60 textures of 512 x 512 (software card).

## Different from the C#

What the C# does here is from reading it.

- A load of a file that is loading already joins it there, even if it asks for other names, which then never come. Here they do.
- Unloading during a load leaves it half loaded there, or marked as complete.
- After something in use was unloaded, its old rank stays there, so a later container can't fill the name.
- An older load can undo a reload there, and a reload is dropped if the file got an entry before it.
- The project's own `map/tx` isn't looked at in Dark Souls there.
- `unload_container` doesn't wait until nothing loads.
- A resource that is replaced only sends `Loaded` to listeners, so that materials don't blink.

Left out: the garbage collection after a load, the flush of the geometry, the limit of 4 ms a frame (there is a thread for it), `CompleteRelease`,
`TempHandleFromResource`, `TryFind`, `AccessEditOnly`, and the compass texture, which the page draws.

## For the packages that build on it

- `Pool::requested` only knows names that someone still holds a `Handle` or a `Listener` for. A model must keep those of its
  textures, or nobody looks for them.
- Listeners hold up everything that is delivered. Send a change to the scene (`scene_changes` of renderer-scene-core) and return.
- The memory of a model's geometry on its way to the graphics card isn't counted, as in the C#.
- A resource that nobody ever used stays until `unload_unused`.
- Whether a model is read in full depends on the editor in front in the C#. Here whoever loads it has to say so.
