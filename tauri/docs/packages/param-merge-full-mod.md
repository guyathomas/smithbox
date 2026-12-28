# Full mod merge

If the output includes a merged regulation, Smithbox also [checks its original game file](param-merge.md).
If another tool or a game update replaces that data, reload the project before analysing the mods again.

Select a project with the Param Editor loaded, then open Project Merge. Pick two or more saved mod folders for that game. Order matters. The tool compares a later source with the accumulated earlier sources using the selected game's original files where applicable.

Smithbox counts a source folder once, even if you also selected a symbolic link to it. On a case-sensitive drive, `Mods/First` and `Mods/first` can be two different folders. Both participate in the merge in the order you chose, including their regulation changes. The game paths inside each folder still use case-insensitive comparisons.

Analyse first, then review the file list and conflicts. The review groups paths without regard to case, skips project metadata and identifies identical files. It can merge regulation fields, nested binders, material parameters and samplers, scripts, GPARAM, Time Act and FX entries. Unsupported differences stay available as whole-file or whole-entry choices. Manual values are available for supported fields. Bulk choices use the filters shown in the review.

Changing an earlier choice can alter the conflicts shown for later sources. A choice only carries over when the same inputs still apply. For an editor-specific merge, Smithbox checks the input bytes and earlier sources' decisions even when the descriptions in the review stay the same. Reanalyse after changing source files, options or the project's parameter data.

Build to a new or empty folder outside every source tree. The task verifies the sources and active review before publishing the staged tree. The optional report is `SMITHBOX_MERGE_REPORT.txt`. Keep your source folders intact for future merges.

The build also checks the staged files against the bytes it wrote and verifies that the staging folders and destination have not been replaced. If another program adds or edits a staged file, publication stops. Cleanup leaves those changes in place. Inspect the reported folder before trying again.

Automated coverage in `crates/ed-tools/tests/full_mod.rs` includes ordering and filtering, nested compressed entries, duplicate names, MATBIN and regulation fields, three-source choice invalidation, format services, changed inputs and unsafe destinations. UI tests live alongside the project panel. The backend and panel received independent source review. A side-by-side run on users' mod folders in both applications remains unverified.
