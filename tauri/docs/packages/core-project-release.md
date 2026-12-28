# Project Release

The Release tab builds a ZIP from the saved files of the row selected in Projects. A single click
can select a closed project while another stays open. Check the name and folder above the release
settings. Each command looks up the registered project and rejects a changed folder or session.
Opening Release for a closed project does not load game archives or run save recovery.

Save the editors whose changes belong in the release before reviewing the list. The tab reports
unsaved editors for the selected project and never adds files from the game's fallback directory.

## Reviewing the archive

The output folder defaults to the parent of the project. The archive name defaults to the
project name. An optional folder inside the ZIP can contain several path components.
Patterns in Extra Exclusions apply after the built-in rules. The two tables show the paths,
file sizes and reasons for exclusions. A folder that is excluded as a unit shows the count and
combined size of the files inside it. A warning identifies incomplete counts. An unreadable folder
blocks the release unless an exclusion covers the folder itself.
Both slash styles separate directories in exclusions. For example, `private\*.txt`
excludes text files directly in `private`, and `draft\` matches folders named `draft`.

The settings live in `.smithbox/Project/Release.json`. Its four fields are `OutputFolder`,
`ArchiveName`, `RootFolder` and `ExcludePatterns`. The editor checks the saved values before
overwriting them, retains additional JSON keys, and reports changes from another editor.
If the saved output folder is unavailable, change it in the panel or clear it to restore
the default. The editor checks the new destination before saving the change.

Creating an archive inside the project needs confirmation. Replacing an existing ZIP needs
another confirmation. The writer stages the archive beside the target, streams file data in
chunks and rechecks the file list, settings and target before committing. Cancelling the job
or detecting a conflict leaves the previous ZIP in place. The reviewed file sizes describe the
inputs. The completion message reports the size of the finished archive.

## Compatibility and checks

The reference files are `Release/ProjectReleaseBuilder.cs` and `GUI/ProjectReleaseView.cs`
in the C# Project Editor. `parity-app/Generators/CoreProjectRelease.cs` records scan order,
exclusions, counts, paths and ZIP entries. Rust also checks for links, unsafe Windows paths
and case-insensitive file and directory collisions. The review records the identities of the
project and the closest existing output directory. A replacement directory requires a new review,
even if its path is unchanged. If the output includes new subfolders, the writer checks their
original parent again before publishing the ZIP.

For each input and any existing archive, the editor compares file identity, length, last-write
time and the status-change time where the drive supports it. It rechecks the open input handle
as well as its path. A filesystem that supplies only coarse timestamps can miss an in-place
rewrite of the same size. The editor also rechecks the project folder and any new JSON keys
before saving release settings.

Run `cargo test --locked -p ed-project --lib release::` in `tauri`. The browser test
`ui/e2e/core-project-release.spec.ts` exercises the flow from choosing an archive name
through changing an input, refreshing, creating and replacing an archive. It also selects a second,
closed project and checks that the first archive and its settings remain unchanged.

For a manual check, open a copy of a project in each editor and compare the two file lists.
Extract the ZIP on Windows and check the folder names, then cancel a replacement and confirm
the original archive still opens.
