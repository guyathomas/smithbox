# Map lists and AI threads

The Map Editor exposes four tools for its companion files. Load Lists edits Shift-JIS text, Entry File Lists edits ENFL
paths and values, Parts Token ID Lists edits AC6 token binders, and AI Thread Info assigns enemies to thread slots.
The Rust commands live in `ed-maptools/src/lists`. The panels live in `ui/src/editors/maptools/lists`.
The C# references are the corresponding tools under `Tools/{Load List,Entry File List,Parts Token ID List,AI Thread Info}`.

## Document ownership

The four panels share one project bank. Opening the same path in two views returns the same document. The editor checks
the locator and the requested file type before decoding anything. New files are checked for conflicts again when saved.
Each edit records a step in the view's Map Editor history. Other views see the new document version, and the backend
rejects edits from outdated pages.

| Command under `map/lists/` | Purpose |
|---|---|
| `files`, `show` | List the documents of a kind and page through rows, owners, map diagnostics and parameter names |
| `open`, `create` | Read a listed file, copy an entry file, or create an AC6 mission |
| `edit`, `import` | Change rows or text, generate assignments, or look up an entry in the other lists |
| `blocks` | Find AC6 block numbers across open and unopened missions |
| `save`, `revert` | Write one document or discard its edits and undo steps |
| `save-kind`, `revert-kind` | Check the full set of dirty revisions before acting on a group |

The `ToolFiles` service contributes the same pending files to Map Editor Save All. A grouped save reports failures by
file. An unsaved new file disappears on revert. A saved document reverts to its last saved snapshot.

## Format details

- The load list preserves original bytes when unchanged, including duplicate Shift-JIS encodings, line endings and padding.
  The raw editor and the line view use the same model. Hiding blank lines keeps their row numbers and bytes.
- For an ENFL import the editor prefers open documents and searches other files without opening more documents. It keeps
  the spelling and opaque 64-bit value together. The source or explicit blank choice stays with the undoable edit.
- Parts Token ID Lists compares the loaded map's enemies and dummy enemies with the selected token binder. Multiple binders
  remain independently selectable.
- AC6 mission labels come from `MissionParam`. Block lookup uses open documents first. Generation skips dummy enemies,
  continues slot numbering across maps, and requires each listed map to be loaded. Invalid slot and enemy indices are rejected.

## Verification

The C# generator is `parity-app/Generators/MaptoolsListFiles.cs`. Byte comparisons live in `src/lists/reference.rs`.
`tests/lists.rs` and `tests/list_files.rs` exercise the commands, histories, stale revisions and saved files in synthetic
projects. `list-files.test.ts` exercises the four panels in Chromium. The end-to-end projects are covered by
`e2e/map-lists.spec.ts` and `e2e/map-list-files.spec.ts`. Real game verification remains G90 in
[what is to verify](../PROGRESS/to-verify.md).
