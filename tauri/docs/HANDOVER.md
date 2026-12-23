# Handover: the Rust rewrite of Smithbox

Start here. The goal is the whole of Smithbox (about 690,000 lines of C# besides the format libraries) rewritten in Rust
with a web interface on Tauri 3, with no .NET at the end. The C# application in `src/` stays unchanged as the reference.

## Decided by the maintainer

- A full Rust rewrite, not a C# backend behind a web interface.
- One pull request per milestone. Review it, address the findings once, merge it when CI is green.
- A macOS job that is stuck on billing doesn't hold up a merge.
- Work in parallel as much as is useful.
- The rules in the root `CLAUDE.md`: no Python, no deleting (move to `.archive`), no force-push, don't launch the
  application to verify, how text fields and dialogs apply their values.

## Where things stand

| Part | State |
|---|---|
| Milestone 1: `sb-io`, C# reference data (`parity`) | Merged, PR #1 |
| Milestone 2: `sb-containers`, `sb-params` | Merged, PR #2 |
| Milestone 3: `sb-scripts`, `sb-assets`, `sb-havok` | Merged, PR #3 |
| `parity-app`: reference data from the C# application itself | The project is there, no generator yet |
| Remaining file formats | Being written: `tauri/unfinished` on the branch `claude/tauri-handover`, not on main |
| Shared design (`docs/architecture.md`), order of work (`docs/waves.md`, `docs/packages.tsv`) | Settled. The critics' findings are worked in: `docs/design-findings.md` |
| The application, every editor, the 3D view | Not started. There is nothing to run yet |

No real game file has ever been read: none were available. Everything is compared with what the C# library writes.
Kraken compression (Sekiro, Elden Ring, AC6, Nightreign) was only tested with a stand-in for Oodle.

### `unfinished/`

Only on the branch `claude/tauri-handover`. A copy of work in progress. It isn't part of the build and may not compile. How far each piece is:
`docs/formats/<piece>.md` is the report of the agent that wrote it, and `<piece>-check.md` that of the one that checked
it. A piece without a report was still being written, one without a check still has to be checked. Each folder has the new
files at their paths under `tauri/`, and `changes.patch` for edits to existing files (its paths start at the repository
root).

| Folder | What it is |
|---|---|
| `msb` | `sb-fields` (by-name access to objects for every property editor) and `sb-msb`: engine, table generator, Elden Ring |
| `nav` | `sb-nav`: NVA, NVC, NVM, MCP, MCG, NGP |
| `mapfiles` | `sb-mapfiles`: small map and model companion formats |
| `fxr3`, `ffxdlse`, `fxr1` | Three modules of one crate, `sb-fx`. Merge their `lib.rs` and `Cargo.toml` |
| `gfx-facegen` | `sb-gfx`, `sb-facegen` |
| `script-misc` | MQB, EDD and BHV for `sb-scripts`; ASTC and console textures for `sb-assets` |

## The plan

- `map-<area>.md`: what the C# does in each area, with file names, formats and rules that existing projects depend on.
- The work packages, 257 pieces that one agent can finish, with their dependencies and how to check them, are tables in
  the maps: `map-param.md`, and part 2 (`map-<area>-2.md`) of the other areas.
- `architecture.md` and `architecture/`: the design all pieces share. Read it before writing anything above the file formats.
- `packages.tsv`: every package with its crate, wave and dependencies. `crates.txt` is the order of the crates. After a change run
  `sh tauri/ci/check-packages.sh`.
- `waves.md`: the same packages by pull request.
- `wave-1.md`: what each package of wave 1 does, owns and exports, and what the maintainer checks at its end.
- `design-findings.md`: what was wrong with the first design and where it was settled.
- `formats/`: what was ported in each unfinished piece, C# bugs found on the way, and what wasn't verified.
- `decisions.md`: choices the design has to fit.

### Next, in this order

1. Finish `unfinished/`, have each piece checked by someone who didn't write it, and merge it as milestone 4.
2. The map formats of the other games, in parallel once `sb-msb` works for Elden Ring: Nightreign and Duskbloods; AC6 and
   Dark Souls 2; Sekiro and Dark Souls 3; Bloodborne, Demon's Souls and Dark Souls 1.
3. Wave 1 of `waves.md`: project loading and saving, undo, the Tauri window, the interface components, and the Param Editor
   from end to end. `arch-scaffold` runs first and alone: it writes the shared types and the crates of this wave (`wave-1.md`). This is the first thing the maintainer can run, on Windows with real game files.
4. Beside wave 1, when an agent is free: the packages of wave 2 with nothing in the last column of `packages.tsv`, or only formats.
5. The later waves. A package starts when those it depends on are merged.

The 3D view: draw in Rust with wgpu and send finished frames to the page (`map-renderer.md`). How fast that is hasn't been
measured. Do that before building on it (`renderer-presenter`).

## How to work on a piece

1. Read `../README.md`, "Porting a format". It is the standard for all of this.
2. Give each agent its own git worktree and one of three `CARGO_TARGET_DIR` slots (`architecture/working.md`). A sparse checkout without `src/Smithbox.Data`
   saves 550 MB each.
3. Get reference data from the C#:
   - `parity` for the format libraries
   - `parity-app` for the application. Build it once (minutes), then pass
     `-p:AppBinaries=<its output folder>` so that a generator runs in seconds
   - `-p:Only=<Generator>` compiles one generator, `--artifacts-path <folder>` keeps parallel builds apart
4. Have another agent try to break the result. In milestones 1 to 3 that found real faults every time, mostly in damaged
   files and in the "Ignore asserts" setting.
5. Before a pull request: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
   `cargo test --workspace --locked`. Add new packages to `src/Smithbox.Data/Licenses/THIRD-PARTY-NOTICES.txt`.

### Bugs in the C# application, for the maintainer to decide on

- TAE: when an animation's last event has no event group after it, its parameters are read too far. Some saved files can't
  be opened again, and some Demon's Souls files grow with every save (`TAE.cs`, `previousAnimNeedsParamGen`). Fixed in the
  Rust.
- LUAINFO without goals and short LUAGNL with one name are written in a form that can't be read again. The Rust refuses.
- Damaged compressed data is accepted without a message. The Rust does the same so far.
- More, per format, in `formats/`.

### Things that cost time once

- Rust's Shift JIS and lowercasing differ from .NET's. Use `sb_io::encoding`.
- `flate2` is pinned to 1.1.8: a newer one compresses differently from .NET 10.
- `*.out` is ignored by git, so fixtures can't use that name.
- `tauri-plugin-dialog` needs `default-features = false, features = ["xdg-portal"]` on Linux, or its GTK clashes with
  Tauri's. Versions that compiled together: tauri 3.0.0-alpha.7, tauri-build 3.0.0-alpha.5, tauri-runtime-wry
  3.0.0-alpha.7, tauri-plugin-dialog 3.0.0-alpha.4; on npm @tauri-apps/api 3.0.0-alpha.4, @tauri-apps/cli 3.0.0-alpha.7.
- Tauri 3 makes the application choose its runtime: `tauri::Builder::default().runtime(tauri_runtime_wry::Wry::default())`.

### Setting up a fresh Linux machine

Only the C# reference data needs .NET, and only the application needs the libraries. Rust installs the version in
`../rust-toolchain.toml` by itself.

```
apt-get update && apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev librsvg2-dev libxdo-dev build-essential
curl -fsSL https://dot.net/v1/dotnet-install.sh -o /tmp/dotnet-install.sh
bash /tmp/dotnet-install.sh --channel 10.0 --install-dir /root/.dotnet
ln -sf /root/.dotnet/dotnet /usr/local/bin/dotnet
```
