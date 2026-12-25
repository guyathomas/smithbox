# Smithbox on Tauri 3

A rewrite of Smithbox in Rust with a web interface, on Tauri 3. It lives beside the C# application (`src/`), which stays
the released program and the reference for behaviour until the rewrite covers it.

The plan and the state of the work are in [docs/HANDOVER.md](docs/HANDOVER.md).

## Layout

Crates arrive one milestone at a time: one listed here without a folder hasn't been ported yet.

| Folder | What it is |
|---|---|
| `crates/sb-io` | Endian-aware reader and writer, and the text encodings. Every format builds on it |
| `crates/sb-containers` | DCX compression, binders (BND/BXF), BHD5 archives, encryption |
| `crates/sb-params` | PARAM, PARAMDEF, PARAMTDF |
| `crates/sb-scripts` | EMEVD, ESD, TAE, FMG, GPARAM |
| `crates/sb-assets` | FLVER, TPF, MTD, MATBIN |
| `crates/sb-havok` | Havok packfiles and tagfiles |
| `crates/sb-gfx` | Scaleform movies (GFX) |
| `crates/sb-nav` | Navmeshes and their graphs (NVA, NVC, NVM, MCP, MCG, NGP) |
| `crates/sb-recast` | Walkable polygons from triangles, for generating navmeshes: a port of DotRecast |
| `crates/sb-navmesh` | Navmeshes of a map: joining their files, checking, editing and generating them |
| `crates/sb-mapfiles` | The smaller files that go with maps |
| `crates/sb-fx` | Effects (FXR3, FXR1, FFXDLSE) and Demon's Souls' ESD |
| `crates/sb-facegen` | FaceGen models (TRI, EGM, EGT, CTL) and FLVER2TRI |
| `crates/sb-sound` | Sounds: FMOD banks and event projects (FSB, FEV), Wwise banks (BNK, WEM), and the rules for their names |
| `crates/sb-fields` | Access to the fields of any object by name, for the property editors |
| `crates/sb-msb` | Maps (MSB) |
| `crates/sb-maps` | Maps as the editors load and save them, and what is known about their fields |
| `crates/sb-hkgeom` | Collision and navigation geometry in Havok files |
| `crates/sb-collision` | What the collision editors do to a mesh: moving, cutting, simplifying, fall walls, new shapes, names |
| `crates/sb-fbx` | FBX files (binary and ASCII), and animations and skinned meshes in them |
| `crates/sb-fxmodel` | One model over the effect files of every game, and the simulation that previews them |
| `crates/sb-viewport` | The viewport without a GPU or a window: transforms, rays, boxes, draw groups, input, the camera, selecting, several edits as one step |
| `crates/sb-render` | The 3D view on the graphics card: devices, pools of buffers, shaders, pipelines, and what a scene draws in which order |
| `crates/sb-lua` | Lua and Havok Script: compiler, decompiler, and what the script editor needs to understand a script |
| `crates/sb-resources` | What the renderer loads: animation data (to come) and material definitions |
| `crates/sb-contract` | What all editors share: projects, commands, tasks, events, edits, properties, lists. Start here for anything above the formats |
| `crates/sb-settings` | Settings, shortcuts, themes, texts |
| `crates/sb-project` | Project files over the game's files, and what is known about a project |
| `crates/sb-edit` | Undo and saving |
| `crates/sb-gameread` | Checks files the way the games read them, before they are written |
| `crates/sb-core` | Opening projects, logs, the property grid's commands, filters |
| `crates/sb-process` | The link to the running game: its memory, reloading its world and characters |
| `crates/ed-gparam` | GPARAM Editor |
| `crates/ed-param` | Param Editor |
| `crates/ed-project` | Project Editor |
| `crates/ed-emevd` | EMEVD Editor |
| `crates/ed-lua` | Lua Editor, and the simulation of its AI scripts |
| `crates/ed-sound` | Sound Editor: playing, exporting and bringing back sounds |
| `headless` | Puts all commands together, and serves them and the interface to a browser, for development and tests |
| `app` | The Tauri program |
| `ui` | The interface (Svelte) |
| `parity` | C# program that writes the test fixtures with the original libraries |
| `parity-app` | The same for behaviour that is in the C# application rather than its libraries |

## Building and testing

```
cargo test                     # in this folder; needs no .NET and no game files
dotnet run --project parity -c Release-linux -- [generator]     # rewrite the fixtures (Release-win on Windows)
```

The interface needs Node 22 and pnpm (`corepack enable`), and the program the libraries in
[docs/HANDOVER.md](docs/HANDOVER.md) on Linux.

```
cd ui && pnpm install && pnpm build
pnpm check && pnpm format:check && pnpm test && pnpm e2e       # set PLAYWRIGHT_CHROMIUM if Playwright has no browser of its own
cargo run -p headless          # the interface in a browser, http://127.0.0.1:1430. With `pnpm dev` beside it: port 5173, reloads by itself
cargo run -p app               # the program, with the page from ui/dist
UPDATE_BINDINGS=1 cargo test   # after a change to a command or its types: rewrites ui/src/bindings
```

`sh ci/check.sh` runs all checks before a merge. Pull requests have no CI. The workflow `tauri.yml`, started by hand, runs the tests
on Windows too and attaches a download that runs there, `Smithbox-Tauri`. For macOS both only type-check (`ci/no-cc.sh` explains how), so linking, packaging
and running there need a real Mac; [PROGRESS.md](docs/PROGRESS.md#on-a-mac) says how that went.

## Porting a format

A save must never change data the user didn't edit, so a port is done when it writes the bytes the C# library writes.
Only compressed data may differ, since .NET's compressors aren't the same: what it decompresses to must not.

1. Port from the C# source in `src/Andre` or `src/Havok`, not from memory or other tools' documentation. Keep the read
   and write order the same; that is what makes the output identical. Where the C# has a quirk that affects output, keep
   it, with a comment. Where the C# is plainly wrong, keep its output and note it for the maintainers.
2. Implement `sb_io::SoulsFile`. A file's fields are plain public Rust fields named after the C# ones in snake_case, so
   both sources can be read side by side. Use enums with data for class hierarchies.
3. Never panic on file contents: damaged files and mods with odd values are normal input. Return `sb_io::Error`. Check
   counts and offsets before allocating or indexing. No `unwrap`, unchecked arithmetic on file values or `as` casts that
   silently lose data, unless the C# truncates the same way.
4. Keep unknown values (`unk04`) rather than dropping them, even when they are usually constant.
5. Add a generator in `parity/Generators/<Name>.cs` that writes files with the C# library, together with JSON of the values it reads.
   Cover every game version, both byte orders and the empty case. Then test in `crates/<crate>/tests/`: read the file,
   compare the values with the JSON, write it, compare the bytes. Keep a crate's fixtures under about 2 MB.
