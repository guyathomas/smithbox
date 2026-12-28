# Portable builds and desktop updates

The [build instructions](../../packaging/README.md) cover the native prerequisites, release filenames,
decoder sources and verification commands. The manual [Tauri workflow](../../../.github/workflows/tauri.yml)
assembles artifacts for review. Publishing a GitHub release is a separate step.

## What the package contains

The `sb-release` crate packages the desktop program, the `Smithbox.Mcp` bridge, the audio decoder,
assets, licenses and a versioned `smithbox-tauri.json` manifest inside a `Smithbox-Tauri` folder.
Windows executables have the `.exe` suffix. The decoder lives under `vgmstream` with nine additional
DLLs on Windows. The package includes `Assets/SOUND`, `Assets/TAE` and the port's `Assets/Tauri`.
The user supplies game data and any required Oodle libraries.

The Windows and Linux builds check the SHA-256 digest of the official r2168 decoder ZIP.
Apple silicon builds use pinned sources to keep the decoder independent of Homebrew libraries.
Keep the matching source archive and license texts with the build. Review the corresponding
sources for the Windows and Linux binaries before redistribution.

## How the desktop updater works

**Help → Check for updates** requests the latest stable release of `vawser/Smithbox`.
The [C# updater](../../../src/Smithbox.Program/Updater/ProgramUpdater.cs) selects the first
`.zip` asset. Its release ZIP can coexist with all three portable builds because their ZIP
archives use the `.sbpackage` suffix. Use a numeric tag matching the Cargo version.

1. The desktop app compares versions and looks for the exact filename for its operating system
   and architecture. The dialog distinguishes a missing package from a missing SHA-256 digest.
2. After the user chooses a folder, the installer checks the release tag, asset ID and digest again.
   It verifies the downloaded size and SHA-256 before extracting. The download limit is 2 GiB.
3. The installer checks paths, duplicate entries, executable formats, the required files and the
   manifest. It allows up to 100,000 entries and 8 GiB of expanded data. It uses the archive's
   manifest and compares the written bytes with each file on disk. It checks the directory inventory,
   file identities, folder selection and cancellation before moving the installation into place.
   The final checks can detect edits up to each path's last inspection. They cannot lock the whole tree.
4. The result is a fresh `Smithbox-Tauri-<version>` subfolder. Existing versions stay in place.
   Cleanup removes unchanged files created by this extraction and empty directories it created.
   A moved folder or a file changed by another program can therefore remain after a failed install.

## Checks in this checkout

Run these commands in `tauri/` after installing the UI dependencies and configuring Chromium.

```sh
cargo test --locked -p sb-release
(cd ui && pnpm test src/lib/shell/tests/updates.test.ts)
```

The [C# fixture generator](../../parity-app/Generators/CoreUpdaterRelease.cs) records 24 version
parsing cases. Rust tests use in-memory releases and sample binary headers to exercise all three
platforms, changed offers, cancellation and folder replacement. The browser tests use a mock backend.
The [Linux checks](../PROGRESS.md#local-integration) exercised both the official decoder and a
source build on a synthetic two-track FSB, comparing the decoded samples.

## Native verification still pending

The checkout contains the build recipes and tests. Complete desktop builds and clean-machine runs
on each target remain part of [W56](../PROGRESS/to-verify.md). On Windows x86-64, Linux x86-64
and Apple silicon macOS, run the native packaging script and verify the extracted program opens,
the assets load, sound plays and exports, and an MCP client can connect. On macOS also check
signing, quarantine and notarization. Use an older installation and a newer matching release to
check side-by-side installation and access to existing projects and settings.
