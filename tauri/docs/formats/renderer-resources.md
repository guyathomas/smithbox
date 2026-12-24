# renderer-resources

Module `resources` of `crates/sb-render`: loads models, textures, collision and navmeshes in the background and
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

## How it was checked

`parity-app/Generators/RendererResources.cs` runs the C# for `tests/fixtures/resources`. It lets `ContainerLoadAction` and `ResourcePool` work
on made-up files, with stages in the job that write down what they get, so nothing needs a graphics card.

- `tests/resources/compared.rs`: 52 loads of single containers, each kind by itself, and 150 rows of up to eight loads at random (kinds, names,
  access, reload, `release_priority`, files in the project, outside and in memory), with BND4 and BND3. After each load the
  pool has the same resources with the same place, access and text, and the same containers count as loaded in full.
- `src/resources/tests.rs`: what a file is by its name, the profiles of the budget, the estimate of the progress, and where missing textures are looked
  for in nine games. There the containers bring nothing, so that five searches after each other show how it goes on.
- `tests/resources/main.rs`, `more.rs` and `missing.rs`: what the C# does otherwise or what is only there in time: joining, unloading during a load, panics,
  damaged files, the end of the project, a lost card, listeners, another number of readers, four rounds, textures read again.

A second reader compared the module with the C# line by line. Found and fixed:

- A file that is compressed inside its binder (`c1001.flver.dcx`) reached the loader compressed.
- The data of `x.tpfbhd.dcx` was looked for as `x.tpfbdt`, not `x.tpfbdt.dcx`.
- After a load for drawing and then one with full access, a container counted as loaded for drawing only, and was read again.
- Of two effect binders with the same rank, lower case decided and not upper case. It makes no difference for any texture in the shipped tables.

Eleven mistakes made on purpose, one at a time: the tests noticed nine. For one a test was added (a texture that a rule had brought is looked for again
when it has gone). The last changes nothing: `uploads.rs` also ends without looking whether the card is lost, because polling fails then.

The tests that don't only compare passed 48 times, with four runs at once.

Not tried: real game files, a real graphics card, and Windows and macOS, for which the code is only type-checked.
The longest frame was 9 and 26 ms in two runs with 60 textures of 512 x 512 loading (software card).

## Different from the C#

What the C# does here is from reading it.

- A load of a file that is loading already joins it there, even if it asks for other names, which then never come. Here they do.
- Unloading during a load leaves it half loaded there, or marked as complete.
- After something in use was unloaded, its old rank stays there, so a later container can't fill the name.
- An older load can undo a reload there, and a reload is dropped if the file got an entry before it.
- The project's own `map/tx` isn't looked at in Dark Souls there.
- `unload_container` doesn't wait until nothing loads.
- A resource that is replaced only sends `Loaded` to listeners, so that materials don't blink.
- A container from memory has a place of its own in the order. There one with the name of a file takes that file's place.
- When a resource goes that a second container has too, but didn't bring because it was there, that container no longer counts as
  loaded in full. There it does, and loading it again brings nothing. The same goes for a resource that is replaced by one with less access.
- A compendium that can't be read is logged, and the collision is loaded without. There the whole binder fails.
- The progress of loads with the same name is estimated from all their containers together, there for each load by itself. A category whose loads
  found nothing is shown as done, there as waiting unless it was marked. What fails counts as done at once, there when its load ends.
- A load from memory never joins another one. There it joins one of the same name.

Left out: the garbage collection after a load, the flush of the geometry, the limit of 4 ms a frame (there is a thread for it), `CompleteRelease`,
`TempHandleFromResource`, `TryFind`, `AccessEditOnly`, and the compass texture, which the page draws.

## For the packages that build on it

- `Pool::requested` only knows names that someone still holds a `Handle` or a `Listener` for. A model must keep those of its
  textures, or nobody looks for them.
- Listeners hold up everything that is delivered. Send a change to the scene (`scene_changes` of renderer-scene-core) and return.
- The memory of a model's geometry on its way to the graphics card isn't counted, as in the C#.
- A resource that nobody ever used stays until `unload_unused`.
- Whether a model is read in full depends on the editor in front in the C#. Here whoever loads it has to say so.
