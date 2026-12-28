# Time Act merge

The Time Act Editor compares the current project's animations with their game copies and one other project, mod folder, binder or loose TAE. The File menu also starts a review from a picked file. A loose file uses the selected source and leaves its sibling Time Acts alone.

- The comparison reads the live bank, including unsaved work and pending HKX imports. Whole binders can add and remove Time Acts. A new character's main animation binder and split binders can be added together after a separate confirmation. Adding files writes the original bytes to new paths immediately.
- The review separates animation properties from events. It matches events against the game, compares timing and contents independently, and preserves local insertions when both sides add at the same position. An added event brings the group it needs. Incompatible groups or ambiguous matching leave a choice of complete bodies.
- Apply checks current animations, binder entries and pending clips against the analysis. A stale item is skipped without overwriting unrelated work. The edits share an undo step and retain the identities of existing animations and events so older history remains usable. A normal save writes the changes.
- Full Mod Merge uses the same comparison for individual TAE files and binder entries, keeps omissions and lets the caller resolve conflicts.

The Rust fixtures in `crates/ed-tae/tests/merge.rs` cover the editor commands, event identity, groups, conflicts, inserted events, additions, removals, clips, split binders, stale changes, undo, redo and whole-mod merging. The Svelte test in `ui/src/editors/tae/merge` covers review and application. Event matching and history received independent source review against the C# merge. Live game data and the C# application have not been exercised here.
