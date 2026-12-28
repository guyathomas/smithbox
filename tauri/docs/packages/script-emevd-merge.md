# Event script merge

The EMEVD Editor's Merge tool compares event scripts from a project, a mod folder or one loose file. Merge from File in the File menu opens the same review directly. The Rust implementation in `ed-emevd/src/merge` follows the editor's C# `Tools/Merge` code.

- The analysis keeps unsaved edits and reads the other files in a worker. It uses the DS2 or SotFS regulation when that is where scripts live. A source containing both compressed and uncompressed copies contributes its compressed one. Only unmatched loose scripts with a known event destination can be copied. Adding a file writes it immediately and preserves its original storage.
- File properties, event presence, rest behavior and instruction lists are separate decisions. Duplicate IDs are excluded from every side to avoid turning ambiguity into a deletion. An unreadable vanilla file falls back to two-way comparison. A deletion never starts selected if the local event changed.
- The line comparison matches equal instructions in order and accounts for layers and parameter bindings. It adjusts skip counts and relocates conflicting static labels. A parameterized skip, ambiguous landing, dynamic jump across a duplicate label or unsafe combination falls back to a body conflict. A divergent alignment over 16 million cells also falls back to a body conflict.
- Taking an event includes its added dependencies. A missing dependency or duplicate Initialize Event gets a warning. An event added by both projects can be assigned a free ID. Only incoming fixed calls are updated, following the calling file and then the game's shared files in order.
- Applying opens the selected files, verifies each selected part against the live data, and stages one undo step. If a new ID stopped being safe, the entire operation is refused to prevent redirecting calls to a different event. Full mod merge uses the same comparisons and line decisions without deletions or cross-file renumbering.

## Verification

Run `cargo test -p ed-emevd --test merge` for synthetic DS3 event files, conflict choices, label and skip repair, retargeting, stale edits, new files, grouped undo and full mod behavior. In `ui`, run `pnpm exec vitest run src/editors/emevd/merge src/editors/gparam/merge src/editors/gparam/transfer/transfer.test.ts` to cover the shared form and settings. The line and jump code has had independent source review. A live comparison with the C# editor and game-file trials of regulation sources are pending.
