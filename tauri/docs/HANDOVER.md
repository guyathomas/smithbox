# Handover: the Rust rewrite of Smithbox

Start here. This page is for somebody who knows nothing of the work so far; everything it needs is in this repository.

The goal is the whole of Smithbox (about 690,000 lines of C# besides the format libraries) rewritten in Rust with a web interface on Tauri 3,
with no .NET at the end. The C# application in `src/` stays unchanged as the reference for behaviour. Everything new is in `tauri/`.

**In one paragraph:** all file formats are ported. The program starts, opens projects, and its Param Editor works from end to end. Of the other
editors the backends are written or under way, but none has a page yet. The 3D view has its foundation and draws nothing of a game so far.
Nothing has been tried with a real game file, a real Oodle library or a real graphics card. On 2026-12-23 the maintainer asked to wrap up;
no package was begun after that.

## Read in this order

1. This page.
2. [PROGRESS.md](PROGRESS.md): the state of every wave and stream, what the maintainer still has to verify, and what is known and open.
3. `../README.md`, "Porting a format": the standard for all of this. `../../CLAUDE.md`: the rules of the repository.
4. [architecture.md](architecture.md) and `architecture/` before writing anything above the file formats; `architecture/working.md` has who
   owns which files, and the tests.
5. The page of the area you go on with, in [handover/](handover/): what is done, what is unfinished and on which branch, and the next step.
6. [traps.md](traps.md): what cost time.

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

1. **Open pull requests and unfinished branches**, listed in [PROGRESS.md](PROGRESS.md#not-merged). Finish or merge these before starting
   anything new, as branches from before a squash-merge get harder to merge with every week.
2. **The maintainer's first tests** ([To verify](PROGRESS.md#to-verify-by-the-maintainer)), when results come in. A fault in reading games,
   Oodle or saving (G1 to G4, O1, O2) goes before everything else. The speed of the 3D view (W13) decides whether
   `renderer-native-surface` is needed.
3. **The rest of waves 2 and 3**: `packages.tsv` against the tables in PROGRESS.md.
4. **Wave 4, the pages of the editors.** For the maintainer this is the step with the most to see, because several backends only
   lack their page: GPARAM, ESD, EMEVD, text, models, time acts. Follow `ed-param` and `ui/src/editors/param` as the example.
5. **Waves 5 and 6**: what needs the 3D view, then merges of mods, the running game, game ports and the release.

## The plan

257 packages, each a piece that one agent can finish, in waves by what they depend on.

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
5. Merge main, then run `sh tauri/ci/check.sh`. It takes 5 to 12 minutes and ends with "All checks passed for <commit>". It needs a clean
   worktree, `PLAYWRIGHT_CHROMIUM` with the path of a Chromium, and what its first lines say. Add new packages to
   `src/Smithbox.Data/Licenses/THIRD-PARTY-NOTICES.txt`.
6. Open the pull request with what the maintainer should check, add those lines to `PROGRESS/to-verify.md`, and squash-merge.

With several ready pull requests: `sh tauri/ci/check-together.sh <branch>...` merges them onto main locally and checks the result once. Then
merge each of them at exactly the commit it named. Two that are fine alone can fail together.

### A build for the maintainer

`tauri.yml` is started by hand on GitHub (Actions, "Run workflow", branch main). Its job "Windows program" leaves the download
`Smithbox-Tauri`, a folder that runs on Windows; the same run executes the tests there. For the newer games the maintainer puts the game's own
Oodle DLL (`oo2core_6_win64.dll` or `oo2core_8_win64.dll`) beside the program, or lets it find the game's.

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
