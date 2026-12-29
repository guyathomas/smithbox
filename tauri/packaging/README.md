# Portable Smithbox releases

The desktop program, MCP bridge, audio decoder and project assets travel together in one folder.
A `.sbpackage` file is a ZIP archive. Its suffix keeps the C# updater from selecting a Tauri package
when both editions are attached to the same release.

| Host | Decoder input | Output file |
|---|---|---|
| Windows x86-64 | Official `vgmstream-win64.zip` | `Smithbox-Tauri-windows-x86_64.sbpackage` |
| Linux x86-64 | Official `vgmstream-linux.zip` | `Smithbox-Tauri-linux-x86_64.sbpackage` |
| macOS on Apple silicon | r2168 built from pinned sources | `Smithbox-Tauri-macos-aarch64.sbpackage` |

## Build on the target machine

Use a full checkout with the [desktop prerequisites](../docs/HANDOVER.md). Run in `tauri/` with Bash
(Git Bash on Windows), curl and the default Cargo target directory. Keep the checkout at one revision
throughout the build. The packager reads `src/Smithbox.Data`, `tauri/packaging` and `tauri/assets` from it.

```sh
(cd ui && pnpm install --frozen-lockfile && pnpm build)
cargo build --release --locked -p app -p sb-servers -p sb-release --bin smithbox --bin smithbox-mcp --bin smithbox-package
bash packaging/package-native.sh target/release target/portable
```

Choose a fresh output directory for every build. On Windows and Linux the script downloads the original
[decoder ZIP](https://github.com/vgmstream/vgmstream/releases/tag/r2168). The packager checks the pinned
SHA-256 digest. On macOS use Xcode command line tools, CMake and pkg-config. The upstream Mac binary
requires libraries installed by Homebrew. The local recipe builds the codecs with the CLI and checks
the result with `lipo` and `otool`. A dependency outside the system library locations fails the build.

The manual [Tauri workflow](../../.github/workflows/tauri.yml) runs this process on each host. Its artifacts
expire after 14 days. The Windows folder artifact comes from the same installer test. No step publishes
a GitHub release.

## Check the result

`package-native.sh` already runs [verify-native.sh](verify-native.sh). To repeat the check on a package
you built on this machine, use its exact filename and a new output directory. For example, on Linux run

```sh
bash packaging/verify-native.sh target/portable/Smithbox-Tauri-linux-x86_64.sbpackage target/second-check
```

The package file and the parent of the verification directory must exist. The verification directory
itself must be new. The check runs the desktop extractor, compares the installed assets and licenses with the checkout,
checks the manifest, executable formats and permissions, then decodes both tracks of a synthetic
sound bank with the **extracted decoder**. Use trusted local builds only. The test runs no game or
desktop program. For a native smoke test, open the extracted folder on a clean machine, check languages
and editor assets, play and export a sound and connect the MCP client. Check signing, quarantine and
notarization on macOS before distribution.

To assemble previously built binaries, run `smithbox-package <binaries> <decoder> <output> [target]`.
Supply the unopened release ZIP on Windows or Linux and the newly built `vgmstream-cli` on macOS.
The optional target selects a row of the table, such as `windows-x86_64`. Build the programs for
that architecture first. The output folder must be outside the asset and license trees.

## Audio decoder and corresponding sources

The decoder runs as a separate process. The archive includes the codec license texts under
`Licenses/vgmstream/` and the Windows DLLs where required. `Opus.txt` covers the copies of libopus
in the official Windows decoder (1.6.1) and Linux decoder (1.3.1). The CMake recipe for r2168 enables
GPL components of FFmpeg. Keep the corresponding source, build scripts and license texts available
with any redistributed decoder. Verify the source for each actual binary before publishing, including
the Windows DLLs and the upstream Linux build.

The Apple silicon build also produces `Smithbox-Tauri-decoder-sources.tar`. Keep it with the matching
package. It contains the original downloads, [source URLs and SHA-256 checksums](decoder-sources.txt)
and the build script. To rebuild from that archive, extract it in a new folder whose full path
contains no spaces, as required by FFmpeg. From that folder run

```sh
SMITHBOX_DECODER_ARCHIVES="$PWD/downloads" bash build-decoder.sh rebuilt
```

The script verifies the archives, supplies the r2168 version header and updates the old CELT platform
detection files from the bundled vgmstream tree. It removes the static system runtime flags from
FFmpeg's compiler check while keeping the codec libraries static. It disables automatic detection
of optional libraries so the audio decoder does not depend on Apple video frameworks.
Linux can run the source recipe for verification with a
C toolchain, CMake, pkg-config, NASM and the Autotools prerequisites.

## Measuring viewport performance

The manual Tauri build also creates a stand-alone benchmark. On Windows download
`Smithbox-Frame-Speed`. On Linux or Apple silicon macOS download `Smithbox-Frame-Speed-linux-x86_64`
or `Smithbox-Frame-Speed-macos-aarch64` and unpack the enclosed tar archive to keep the executable bit.
The benchmark uses a synthetic scene. It requires no game installation.

Run `Smithbox-Frame-Speed` on the physical graphics adapter used for editing. Keep the window visible
and focused until the run completes and keep the resulting `Smithbox-Frame-Speed.txt`. Check for
`Window    desktop webview`. External browser runs and runs that lost focus provide diagnostics only.
The [measurement guide](../docs/packages/renderer-native-surface.md) explains how to compare runs. The report includes
the graphics backend, frame delivery and the texture indexing check. Use a C# input timing measured
on the same machine for the comparison in [W13](../docs/PROGRESS/to-verify.md). The report leaves
the latency comparison open if that timing is missing.

## Updates

**Help → Check for updates** reads the latest stable release of
[vawser/Smithbox](https://github.com/vawser/Smithbox/releases). Use a numeric tag matching the Cargo
version, optionally prefixed with `v`. Keep the exact filename above and check that GitHub reports its
SHA-256 digest. The updater requires a newer version and a matching platform, name and digest.

After confirmation and folder selection, Smithbox checks the offer again and verifies the downloaded
archive before installing it in a new `Smithbox-Tauri-<version>` subfolder. Start the new executable from
that folder. Keep the existing installation for rollback. Game data and Oodle libraries are supplied
by the user.
