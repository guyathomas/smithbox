# Handover: the Rust rewrite of Smithbox

Start here. This page is for somebody who knows nothing of the work so far; everything it needs is in this repository.

The goal is the whole of Smithbox (about 690,000 lines of C# besides the format libraries) rewritten in Rust with a web interface on Tauri 3,
with no .NET at the end. The C# application in `src/` stays unchanged as the reference for behaviour. Everything new is in `tauri/`.

The baseline at 39e08f1bc includes 206 of 262 packages. This checkout combines additional editor tools, 3D previews,
merge workflows, integrations and portable packaging. See [local integration](PROGRESS.md#local-integration)
for test coverage, [remaining work](plan-remaining.md) for what still needs attention and
[the manual checks](PROGRESS/to-verify.md) for real game data and hardware.

## Read in this order

1. This page.
2. [PROGRESS.md](PROGRESS.md): the state of every wave and stream, what the maintainer still has to verify, and what is known and open.
3. `../README.md`, "Porting a format": the standard for all of this. `../../CLAUDE.md`: the rules of the repository.
4. [architecture.md](architecture.md) and `architecture/` before writing anything above the file formats; `architecture/working.md` has who
   owns which files, and the tests.
5. The page of the area you go on with, in [handover/](handover/): what is done, what is unfinished and on which branch, and the next step.
6. [traps.md](traps.md): what cost time.
7. [plan-remaining.md](plan-remaining.md): the order of what is left.

## The maintainer's rules

- A full Rust rewrite, not a C# backend behind a web interface. The C# in `src/` isn't changed, except for the list of licences.
- You may commit, push, open and merge pull requests for this work; the rule against commits in `CLAUDE.md` doesn't apply to it. Never
  force-push.
- Merge in small steps: a pull request for each piece that stands on its own. Review it, address the findings once, merge it when the local
  checks pass.
- No CI for pull requests: `sh tauri/ci/check.sh` takes its place. The C# build doesn't run for changes in `tauri/`.
- Keep the plan and the progress in the repository: update `PROGRESS.md` (what to try by hand is in `PROGRESS/to-verify.md`) with every piece, and this page when something on it changes.
- Work in parallel as much as is useful, each agent in its own git worktree.
- Don't launch the application to verify it. Say what the maintainer should check. His checks on Windows can come later and hold up nothing.
- The rest of `CLAUDE.md`: no Python, no deleting (move to `.archive`), how text fields and dialogs apply their values.

## What comes next

1. Start with the [native test results](PROGRESS/native-checkpoint.md). Recheck Windows saves and the remaining renderer and fixture failures before distributing a build.
2. Investigate failures against real data or Oodle as results arrive, especially G1 to G4 and O1 to O2.
3. Use W13 to decide whether a native surface is required. Software Vulkan can verify rendering logic and cannot measure a user's GPU.
4. Follow [the remaining work](plan-remaining.md) through native verification. Keep unavailable game actions disabled.

## The plan

262 packages, each a piece that one agent can finish, in waves by what they depend on.

- `waves.md`: the packages in the order of the work. `packages.tsv`: each with its crate, wave and dependencies. `crates.txt`: the order of
  the crates. After a change run `sh tauri/ci/check-packages.sh`.
- `map-<area>.md` and `map-<area>-2.md`: what the C# does in each area, with file names, formats and rules that existing projects depend on,
  and tables that say what each package is and how to check it.
- `wave-1.md`: what each package of wave 1 does, owns and exports. `packages/<package>.md`: the same for later ones that others build on.
- `formats/<piece>.md`: the report of whoever wrote a piece, with every deliberate difference from the C#; `<piece>-check.md` by the one that
  checked it. Where the two differ, the check is right.
- `design-findings.md`, `decisions.md`, `undo-order.md`: why things are as they are.

## How to work on a piece

1. Take a package whose dependencies are merged. Give each agent its own git worktree and one of three `CARGO_TARGET_DIR` slots
   (`architecture/working.md`).
2. Port from the C# source, not from memory. A save must never change what the user didn't edit.
3. Get reference data from the C#:
   - `parity` for the format libraries
   - `parity-app` for the application. Build it once (minutes), then pass `-p:AppBinaries=<its output folder>` so that a generator runs in
     seconds
   - `-p:Only=<Generator>` compiles one generator, `--artifacts-path <folder>` keeps parallel builds apart
4. Have another agent compare the result with the C# and try to break it, and fix what it finds. That found real faults every time. Code
   without that second look isn't merged.
5. Merge main, then run `sh tauri/ci/check.sh`. It takes a little over an hour and ends with "All checks passed for <commit>". It needs a clean
   worktree, `PLAYWRIGHT_CHROMIUM` with the path of a Chromium, and what its first lines say. Add new packages to
   `src/Smithbox.Data/Licenses/THIRD-PARTY-NOTICES.txt`.
6. Open the pull request with what the maintainer should check, add those lines to `PROGRESS/to-verify.md`, and squash-merge.

With several ready pull requests: `sh tauri/ci/check-together.sh <branch>...` merges them onto main locally and checks the result once. Then
merge each of them at exactly the commit it named. Two that are fine alone can fail together.

### A build for the maintainer

The manual **Tauri** workflow in GitHub Actions builds and tests packages for Windows x86-64,
Linux x86-64 and Apple silicon macOS. It keeps the extracted Windows folder as `Smithbox-Tauri`.
The UI job runs Chromium component tests on Linux and macOS. Linux also runs the browser workflows
against the Rust backend with software Vulkan. Select the UI-only option to repeat those UI jobs without
rebuilding the packages or repeating the Rust unit tests. The default still runs all jobs.
Check macOS menu shortcuts and focus in the desktop window separately.
The [packaging instructions](../packaging/README.md) list artifact names, decoder sources and local checks.
For games that need Oodle, point Smithbox at the installed game or supply its own library. Never put a game library in a release.

## Bugs in the C# application, for the maintainer to decide on

- TAE: when an animation's last event has no event group after it, its parameters are read too far. Some saved files can't
  be opened again, and some Demon's Souls files grow with every save (`TAE.cs`, `previousAnimNeedsParamGen`). Fixed in the
  Rust.
- Time Act Editor: undoing the delete of a time act after a save loses it when another time act took its ID. Fixed in the Rust.
- The light shafts fade out when the camera turns to the sun, because `LightShaftPass.cs` takes the wrong side of the camera for its front.
  Fixed in the Rust. The yaw for a Light1 that turns with the camera (`SceneRenderPipeline.cs`) may have the same mistake.
- Behind the volume of the fog, transparent models get far more of it than what is behind them if they are low: `FogDensity` in `FlverShader.frag`
  grows without an end below the height where the fog begins, but the fog's own shaders level off as the game does. Fixed in the Rust.
- An `.nvm` file with a triangle that points past its vertices keeps everything from being drawn that shares its memory:
  `NVMNavmeshResource.ProcessMesh` never marks its part as filled when it throws.
- Lens flares of effects are hidden by what is on the other half of the screen: `FxBillboard.vert` looks for their source in the depth with the
  height turned over. Fixed in the Rust.
- LUAINFO without goals and short LUAGNL with one name are written in a form that can't be read again. The Rust refuses.
- Damaged compressed data is accepted without a message. The Rust does the same so far.
- More, per format, in `formats/`.

## Versions of Tauri

More in [traps.md](traps.md).

- `tauri-plugin-dialog` needs `default-features = false, features = ["xdg-portal"]` on Linux, or its GTK clashes with
  Tauri's. Versions that compiled together: tauri 3.0.0-alpha.7, tauri-build 3.0.0-alpha.5, tauri-runtime-wry
  3.0.0-alpha.7, tauri-plugin-dialog 3.0.0-alpha.4; on npm @tauri-apps/api 3.0.0-alpha.4, @tauri-apps/cli 3.0.0-alpha.7.
- Tauri 3 makes the application choose its runtime: `tauri::Builder::default().runtime(tauri_runtime_wry::Wry::default())`.

## Setting up a fresh Linux machine

Only the C# reference data needs .NET, and only the application needs the libraries. Rust installs the version in
`../rust-toolchain.toml` by itself.

```
apt-get update && apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev librsvg2-dev libxdo-dev libasound2-dev build-essential
apt-get install -y mesa-vulkan-drivers vulkan-validationlayers   # a graphics card in software, for the tests of the 3D view
curl -fsSL https://dot.net/v1/dotnet-install.sh -o /tmp/dotnet-install.sh
bash /tmp/dotnet-install.sh --channel 10.0 --install-dir /root/.dotnet
ln -sf /root/.dotnet/dotnet /usr/local/bin/dotnet
```
