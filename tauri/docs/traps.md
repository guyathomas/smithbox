# Traps

What cost time in this port, collected from everybody who worked on it. Each line was seen to happen unless it says otherwise. What
belongs to one area is in [handover/](handover/) and in the reports of `formats/` and `packages/`.

## Matching the C# bit for bit

- .NET's `System.Numerics` on x64 fuses multiply-adds in `Transform`, `Lerp` and the products of matrices and quaternions, but not in `Cross`,
  the plain operators, `CreateFromQuaternion` or `GetDeterminant`. Dot products add in pairs, (x+y)+(z+w). Use `sb_io::numerics`.
- Sines, cosines and tangents come from the C library, so the last bit differs between systems. rustc works out those of constants itself in
  an optimised build, so a fixture can also fail only in release.
- .NET reads the text `NaN` as FFC00000 (FFF8000000000000 as f64); `f32::NAN` is 7FC00000. `sb_params::Value` counts all NaNs as equal:
  compare `to_bits()`.
- Floats as text: where two shortest texts are equally near, C# takes the even digit and Rust the higher one (2575636.25 gives `2575636.2`
  and `2575636.3`). C# writes an exponent from 1E+09 up and below 1E-04. A format such as `0.###` rounds to seven significant digits first,
  and keeps the sign of a negative value that becomes 0 (`-0`). Use `sb_params::format_f32` and `parse_f32`.
- `List.Sort` isn't stable. `sb_containers::sort_unstable_dotnet` sorts as it does.
- A `Dictionary` with `Vector3` keys takes +0 and -0 for one key, and all NaNs for one.
- `new Random(seed)`: `NextSingle()` draws again when a value rounds to 1. `PriorityQueue` gives equal priorities in the order of its 4-ary
  heap. `ed-projectile` has both in Rust.
- Shift JIS and lowercasing differ from .NET's: use `sb_io::encoding`. The Lua editor's Shift JIS has a stricter rule of its own,
  `sb_lua::lua_lang::shift_jis`.
- `flate2` is pinned to 1.1.8: a newer one compresses differently from .NET 10.
- The header of a file in a binder always says Zlib. How its contents are compressed only comes out by reading them; a save that trusts the
  header turns Kraken into deflate.
- The C# reader of Havok tagfiles drops a pointer that leads back to an object that is still being read. `sb-havok` keeps it.
- The writer of Havok tagfiles writes a text once when two fields hold the same C# string instance, and twice for equal strings of their own.
  `sb-havok` goes by `Arc<str>`.
- The C# trims the padding behind a time act event's parameters as soon as its animation is shown, so what it saves depends on what was
  looked at. `ed-tae` keeps the padding.

## Reference data from the C#

- `parity-app` runs on Linux, where `Path.GetFileName`, `GetFileNameWithoutExtension` and `Combine` split only at `/`. Names in binders have
  backslashes, so the data differs from what the application does on Windows. Compiling the C# source with a `Path` class that follows the
  Windows rules helps.
- A `Select` without `ToArray()` in a result only runs when the fixture is written, so "before" shows the state after later edits.
- The save path of the C# refuses files that the game couldn't load. `CFG.Current.Project.Project_Check_Files_On_Save = false` turns that off
  in a generator.
- `ProjectVFS.Initialize` finds `Assets/UXM Dictionaries` only when the working directory is `src/Smithbox.Data`.
- Damaged Havok files can make the C# reader take several GB. `DOTNET_GCHeapHardLimit` gives an exception instead.
- The C# can't write a tagfile made from nothing that has an `hkaiAnnotatedStreamingSet`, or the mesh storage materials of Dark Souls
  Remastered.
- `lua502.dll`, the C# application's Lua compiler, runs on Linux under Wine 9 (`apt install wine64`) in a self-contained win-x64 publish of
  the C# wrapper. `/run/user/0` has to exist.

## Made-up projects in tests

- Opening a project brings in the game's whole file dictionary, so it lists hundreds of files that aren't there. The locator of a game without
  such a list and `locator.add(own files)` avoid it (`crates/ed-emevd/tests/emevd_core.rs`).
- `ProjectFiles::status`, the state of a file against the game's copy, is `None` until a comparison in the background is done.
- An alias file of a project adds to the application's list. An ID that should have no name can have one.
- `Param Meta` of a project counts only with the setting `Param_Editor_Enable_Param_Meta_Override`, read when the params load.
- Loose texts of Dark Souls II are only found in the folder where the game has them.

## Saving, reading and undo

- A task that began to read a file before a save still has the old contents when it ends. If the document was saved and closed in between,
  the old file is then shown as clean, and the next save writes over the saved edits. `ed-model`'s `model_core/loading.rs` (`read_then`) counts
  the saves of a file and reads again.
- An edit and its save in two steps can be parted by a reload. Use `sb_edit::edit_and_save`.
- The two files of a split binder can come from before and after a save.
- An action that swaps its value with the document on apply and undo gets wrong values as soon as something else changes it in between. Keep
  the value from before the first apply.
- An edit command calls `project.take_back()?` before it builds its action, or a value that is being dragged becomes the old value of the step.
- A combined step undoes the last action first; [undo-order.md](undo-order.md) lists where the C# gets that wrong.
- A panic inside `edit_project` marks every open document of that editor as unsaved. A panic on a thread that a crate starts by itself ends the
  program, except inside `sb_core::app_host::crash::guarded`.
- Work with the running game only in a task, never while the project is locked. Saves that the user didn't ask for run inside
  `sb_edit::automatic_save`.

## The interface and its tests

- `PLAYWRIGHT_CHROMIUM` has to name a browser, or no page test finds one.
- Two vitest runs on one machine each need their own `--api.port=<n>`; `--browser.api` has no effect. `check.sh`'s browser tests use port 1431.
- `toHaveTextContent('…')` and `getByText('…')` compare the whole text. For a part use a regular expression.
- A test that clicks or types within some 80 ms fails when the machine is busy. Hold a request with a promise that the test releases.
- A lazy component given as `async () => ({ default: X })` is there too soon to show faults of a panel that is made anew. Use a real `import()`.
- A browser test must not expect its tool to be the first one shown in the Tools panel: the next package adds another.
- `holding an arrow key asks for few selections` (`list.test.ts`) fails on a busy machine and passes on its own.
- Don't open the kit's `Popup` from inside the code editor: closing it applies half-typed text.

## Building

- Two worktrees that share a `CARGO_TARGET_DIR` get each other's crates with wrong paths. `ci/clean-own.sh` clears our own crates.
- Set `CARGO_INCREMENTAL=0` where only `check.sh` runs: the incremental folder grew to 18 GB in a few hours.
- Run cargo inside `tauri/`. With `--manifest-path` from outside it takes the machine's own Rust and not the one of `rust-toolchain.toml`.
- A sparse checkout needs all of `src/Smithbox.Data/Assets` and `src/Smithbox.Tests/Golden`, or tests fail for lack of files.
- Two branches that add the same new crate merge `Cargo.lock` without a conflict and with the crate in it twice, and cargo can't read it any
  more. Take main's file and run `cargo metadata` once.
- Two branches can also merge cleanly as text and not compile together. Run the checks on the merged result, not only on each branch.
- The root `.gitignore` leaves out folders named `build` and files `*.exe` and `*.out` without a word.
- The tests of the 3D view need `mesa-vulkan-drivers` on a machine without a graphics card. `check.sh` then says SKIPPED if they didn't run.
  With `vulkan-validationlayers` a test program can crash when two tests open a card at once; `sb-render/tests/common` lets in one at a time.
- A crate's tests can run as Windows programs on Linux: `apt install gcc-mingw-w64-x86-64 wine64`, `rustup target add x86_64-pc-windows-gnu`,
  `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine cargo test -p <crate> --target x86_64-pc-windows-gnu`. `mul_add` rounds wrongly there, for
  no fault of the code.
- The larger a texture table, the more each pass that binds it costs: on a card in software 0.2 ms with 1,024 textures and 8.6 ms with 32,768.

## Git and GitHub

- Pull requests are squash-merged, so a branch that goes on afterwards doesn't share main's history. When it has nothing that main lacks:
  `git merge -s ours <tip of the pushed branch>` on a branch restarted from main joins the two without force.
- The macOS job of `tauri.yml` sometimes ends as "cancelled" because GitHub finds no machine. Running it again has worked.
