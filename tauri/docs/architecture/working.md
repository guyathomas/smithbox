# Architecture: tests and working in parallel

Sections 11 and 12 of [architecture.md](../architecture.md).

## 11. Tests without game files or launching the app

| Layer | Test | Source of truth |
|---|---|---|
| Formats | read, compare JSON, write, compare bytes | `tauri/parity` (C#, format libraries only) |
| Editor logic | command results, saved bytes, search and mass edit output | `tauri/parity-app` (C#, new): references `Smithbox.Program`, builds small projects as `Smithbox.Tests/TestProjects.cs` does |
| Settings, projects, paths | read a C# file, write it, same bytes; the `PathBuilder`, `ProjectFileLocator`, `TextUtils` goldens | `tauri/parity-app`, `Smithbox.Tests/Golden` |
| Actions | `assert_undo(project, action)` in `sb-edit`: apply, undo (bytes as before), redo (bytes as after apply), dirty state, selection | Rust |
| Contract | bindings up to date; every command callable on an empty project without a panic | Rust |
| Components | vitest browser mode with `mockBackend({ 'param/rows': () => [...] })`; an unmocked command fails | Chromium |
| Flows | Playwright, against the mock and against `headless` with a synthetic project | Chromium |
| Renderer | small scenes on lavapipe, compared with a tolerance; shaders compile for every variant | images made by Rust, reviewed once |
| Real games | the same round trips over an installed game, `#[ignore]`, path from `SMITHBOX_GAME_DATA` | the user's machine |

- `mockBackend` is typed by the command interfaces of §4.3, so a mock can't drift from the backend (type-checked).
- Each package has `parity-app/Generators/<PackageId>.cs` and `crates/<crate>/tests/<name>.rs` (§12). Fixtures stay under 2 MB per crate.
- Browsers: `PLAYWRIGHT_CHROMIUM` names the executable, passed through `launchOptions.executablePath`; the version Playwright
  1.66.1 looks for may not be installed.
- `cargo run -p headless -- --demo` serves the page with real commands on http://127.0.0.1:1430. `pnpm e2e` builds the test pages and starts
  `headless` itself; `ui/playwright.config.ts` has its arguments.
- What tests can't show goes to the user: each pull request ends with a checklist of what to try.

## 12. Working in parallel

### What a package owns

A package edits nothing outside this list. Its **id** is the full name (`param-bank`); its **name** drops the area (`bank`). Folders
that belong to one crate or editor use the name, shared folders use the id, because names repeat (`param-bank`, `havok-bank`).

| | Path |
|---|---|
| Rust | `crates/<crate>/src/<name>/` or `<name>.rs`, with `_` for `-`; `register` in it |
| Rust tests | `crates/<crate>/tests/<name>.rs`, fixtures in `tests/fixtures/<name>/` |
| Bindings | `ui/src/bindings/<crate>/<name>.ts`, written by its test |
| Interface | `ui/src/editors/<editor>/<name>/` (`<editor>` as in the crate, so `maptools` has its own folder), or its folder under `lib/` (§3) |
| Browser tests | `ui/e2e/<id>.spec.ts` |
| Reference data | `parity/Generators/<Id>.cs` or `parity-app/Generators/<Id>.cs`, as `ParamBank.cs`, in a C# namespace of its own |
| Texts | `assets/Localization/<language>/<id>.json` |

`sb-contract` and `ui/src/lib/api` are written by `arch-scaffold`; afterwards only the integrator changes them. A package that needs a new dependency, a change to the contract, a new service or a change to another package's
API asks the integrator.

**`arch-scaffold`** runs first and alone; [wave-1.md](../wave-1.md) says what it writes. It makes the crates and modules of wave 1
only. Each later wave starts with a commit by the integrator that adds its crates, modules with an empty `register`, and
dependencies. So `lib.rs`, `Cargo.toml` and `package.json` never have two editors. A new crate also gets a line in
`headless::register`, which `app` uses too. Its `[lints.cargo] unused_dependencies = "allow"` is for dependencies that are there before
the code; the integrator takes it out, with what is still unused, at the end of the wave.

### Order of work in a package

Types and commands first (so the UI side can start against the mock), then logic with tests, then UI. Done means: every
feature its map lists is present or named as missing, the checks below pass for what it owns, someone who didn't write it has
checked it, and the user's checklist is written.

### Building on one machine

The machine these agents share has 4 cores and 15 GB of memory. Format crates alone take up to 1.5 GB of build output for
each worktree, a Tauri build 4.5 GB.

- **At most three agents build at once**, each with `CARGO_BUILD_JOBS=2`. More can read and write.
- **Three build folders, not one per worktree**: `CARGO_TARGET_DIR=/home/user/target-slot-1` to `-3`. Third-party crates are then
  built three times at most. An agent has one slot until it is done; two never share one.
  Cargo mixes up worktrees that share a build folder: a crate built in one is taken for the same crate in the next, with the
  paths (`CARGO_MANIFEST_DIR`) of the first. So the first thing an agent runs in a slot is `ci/clean-own.sh`, which removes our own
  crates and keeps the third-party ones.
- While working: `cargo check -p <crate>` and `cargo test -p <crate> --test <name>`. Before handing over: `cargo test -p <crate>`,
  `cargo clippy -p <crate> --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, and in `ui/` `pnpm check`,
  `pnpm vitest run <its folder>` and `pnpm format:check`.
- Only the integrator builds the workspace, after a merge into the wave's branch.
- Third-party crates are built without debug info (`[profile.dev.package."*"] debug = false`), our own with line tables only.
- Only packages that change `app` build it, with `-p app`; a plain `cargo build` or `cargo test` leaves it out. `headless` has the same commands without Tauri.
- When a package is merged, its worktree is removed. A slot that passes 15 GB is cleaned with `cargo clean`.

### Branches

Packages are local branches. The integrator merges one, or a few that belong together, into a branch from main and opens a pull
request as soon as they are checked and everything builds with them. It also updates `PROGRESS.md`.
