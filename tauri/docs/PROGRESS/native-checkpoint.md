# Native checks after the editor integration

The [Tauri workflow](../../../.github/workflows/tauri.yml) runs on request. Run it on the intended revision
before distributing a build. The following runs cover different revisions.

## Project saves

On Windows, NTFS can give a renamed file the creation time of a file recently removed from its destination.
This could make a successful save look incomplete and leave a recovery journal behind. Across a rename,
Smithbox now checks the volume and full file ID. If the file ID is zero, the creation time must still match.
Before the rename and during rollback, Smithbox checks the full recorded state. Recovery verifies file
contents when the journal includes a publication record. Older records that include the creation time still
require an exact match. Preserve the old copies if a previous save cannot be verified.

On macOS, setting an older modification time can also move the creation time. The backup writer reads the
identity from the open file after setting its time. The [macOS run](https://github.com/guyathomas/smithbox/actions/runs/52426007102/job/162173560633)
passed the held animation export and the regression covering all three backups. The separate folder test
now sets a future modification time so it can exercise a file added after the folder was inspected.

The [focused checks](https://github.com/guyathomas/smithbox/actions/runs/52433551137) passed 118 tests on
Windows and 148 each on macOS and Linux. They cover project files, settings, undo and map saves. The Unix
jobs also test the full mod output folder. See
[W66 and W69](to-verify.md#on-windows-with-the-program) for desktop checks on disposable copies.

## Remaining failures

- [Windows](https://github.com/guyathomas/smithbox/actions/runs/52422928688/job/162163186197) passed the
  seven animation session cases that previously failed on line endings. Running all targets exposed the
  save issues above and separate failures in Cutscene, Havok template paths, Map placement, Param upgrade
  paths, Time Act animation bytes and event flags. In the [run after the rename fix](https://github.com/guyathomas/smithbox/actions/runs/52435128047/job/162204188336),
  25 previously failing tests passed. Of 245 failures, 172 were in the renderer.
- The same run caught an equal-size edit that Param merge could overwrite when the modification time
  was restored and the change time repeated. Param merge now checks the contents of every existing
  destination at review and before replacement. See [W45](to-verify.md#on-windows-with-the-program).
- On the same runner, the DirectX 12 FXC compiler rejected a loop in `LightClusterBuild` with error X3511.
  The renderer tests also reported a missing Vulkan driver, failed pixel comparisons, and subsequent tests
  failed on a poisoned lock. Reproduce the first compiler or driver error before counting later failures
  as separate defects. Check the optimized build on real hardware.
- The macOS runner used an Apple paravirtual GPU. Particles, fog, temporal anti-aliasing and tone mapping
  differed from the reference. Compare the same samples on a physical Mac before changing any tolerance.
  The [macOS rerun](https://github.com/guyathomas/smithbox/actions/runs/52435128047/job/162204188460)
  also timed out waiting for a scene update.

## Other checks

The [Linux Rust job](https://github.com/guyathomas/smithbox/actions/runs/52435128047/job/162204188378)
passed 5,418 tests with 22 ignored. The [macOS UI job](https://github.com/guyathomas/smithbox/actions/runs/52426007102/job/162173560304)
passed 2,161 component tests. The [Linux browser rerun](https://github.com/guyathomas/smithbox/actions/runs/52429496290/job/162193624173)
with software Vulkan passed 145 of 147 workflows. The ESD test now waits for the saved file to appear and
for its contents to change after undo and a second save. The Model test reopens the root menu if the
character query was still loading when the menu opened.

The [next run](https://github.com/guyathomas/smithbox/actions/runs/52435128047/job/162204188503)
passed 146 workflows. The Behavior test now checks the selected name in Properties before using Show in
Outline. The project merge test waits for conflict resolution to finish before replacing the suggested
output folder. See [W70](to-verify.md#on-windows-with-the-program).

The [Linux rerun on c097a7864](https://github.com/guyathomas/smithbox/actions/runs/52441593813/job/162225721664)
passed 2,161 UI tests and all 147 browser workflows. A separate local run exposed a race after a map variant
was made. Two panels reading the same list could report a save in progress and hide the success message.
The reads now take turns. A real save still prevents the list from being read. See
[W71](to-verify.md#on-windows-with-the-program).

The [first packaging run](https://github.com/guyathomas/smithbox/actions/runs/52420285501) checked
installation and audio decoding on Windows x64, Linux x64 and Apple silicon. The
[Windows](https://github.com/guyathomas/smithbox/actions/runs/52435128047/job/162204188285) and
[Linux](https://github.com/guyathomas/smithbox/actions/runs/52435128047/job/162204188379) packages
passed the same checks after the Windows rename fix at `3b74f09ca`. The
[remaining work](../plan-remaining.md) includes tests with installed games, Oodle and physical GPUs.
