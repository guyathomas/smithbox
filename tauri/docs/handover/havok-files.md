# Handover: Havok documents and behaviors (`ed-havok`)

Written on 2026-12-23 for an agent that knows nothing of the sessions before. This stream is the backend of two editors of the C# app: the Havok
Editor (behavior graphs, characters, clips and other `.hkx` files in binders) and the Behavior Editor of Armored Core VI (`.bhv`). It is all in the
crate `tauri/crates/ed-havok`. There are no commands and no pages yet, so the program shows nothing of it.

## State

| Package | Where in `ed-havok/src` | State |
|---|---|---|
| havok-doc-model | `doc_model` | done, two second readers, pull request 69. Its undo was rewritten in pull request 73 |
| havok-bhv-backend | `bhv_backend` | done, two second readers, all findings fixed |
| havok-bank | `bank` | done, two second readers, findings fixed but for those under "Open" |
| havok-behavior-core | `behavior_core` | written and compared with C#; see "Checks" |
| havok-behavior-ops | `behavior_ops` | written and compared with C#; see "Checks" |

The first three are merged. havok-behavior-core and havok-behavior-ops are on the branch `claude/unfinished-havok-behavior`, without a pull request.

The next packages are those with a page: havok-editor-ui, then havok-properties-ui, havok-behavior-views-ui, havok-behavior-actions-ui and havok-behavior-tools,
and beside them havok-bhv-ui (`docs/packages.tsv`, `docs/map-havok.md`, `docs/map-havok-2.md`). havok-editor-ui is the next step: without it nobody can try any of
this with real files.

## How it fits together

- **`doc_model`**: `HavokDocs` is the part of the project with the open files. A `Place` names a value: an object and the steps to a field or element. An edit is planned
  in a `Draft`, which never changes the document, and done by a `HavokAction`. Several views have undo steps of their own in one file. A step names lists, records
  and elements by identity (`steps.rs`), so an element is in a list as long as no step that is done keeps it out, whatever the order of undo. `HavokDoc::follow` tells
  where a place of an earlier moment is now, for results of a search.
- **`bank`**: the open binders. `open_binder` and `open_file` are tasks. `FileChange` is what the file list can do (paste, delete, rename, insert, compress); it changes
  only the list, and the save writes the binder. The save reads the binder again and replaces only what changed here, since other editors save into the same binders. What
  reads a binder has to go through `retry` or `read_steadily`, because a save can change the names between the look at the list and the read.
- **`behavior_editor.rs`** registers one editor for the id `behavior`: for Armored Core VI it is `BhvEditor`, for the other games the bank.
- **`behavior_core`**: `Symbols` are made once per structure of a document, `Behavior` is a document with its symbols and answers questions: names, states, outline, bindings,
  events, checks (`problems`), comparison with the game (`FileChanges`), scans of many files (`Scan`), bookmarks, animations of a character.
- **`behavior_ops`**: a `BehaviorEdit` is one step of undo made of `Operation`s. In C# each operation reads the file as the one before left it (`Sequence`); `BehaviorEdit::run` is that.

## What the packages with pages have to know

- **havok-editor-ui**
  - Call `open_binder` with the view, so that the bank knows what is shown and closes what nothing needs. Tell it with `HavokBank::show(view, None)` when a view closes.
  - A list that was read again and is another one sends `doc-changed` for the document of the binder (`HavokBinder::id`).
  - Colours of the list: `needs_statuses`, then the task `refresh_statuses`, then `status` (by name, also for closed binders) or `status_of`.
  - DCX_KRAK_MAX must not be offered for Elden Ring and Sekiro (`ParamSaveCompression.IsReadBy`, `HavokFileView.cs:580`); the backend doesn't refuse it.
  - After a save, C# also clears the Map Editor's cache of collisions and saves the configuration. Nothing does that yet.
- **havok-bhv-ui**
  - Use `BhvSelection::open`, `select` and `jump`. Draw `BHV_Delete_Unknown_Refs` below the question about deleting. Pass the time act and param sets to `BhvCheckContext`.
    Draw the statuses again when `status_version` changes.
  - Save with `BhvEditor::save`, not only with `pending_files`.
- **havok-behavior-views-ui, havok-behavior-tools**
  - The Problems tool is `scan.run(cx, view, scope, |behavior, sink| ..)` with `Behavior::problems` in it. The closure runs on several threads. Stop when `sink.is_full()`.
  - Keep one `Scan` per tool and view. Load `Bookmarks` with the editor. `Animations::forget` is for a reload button.
- **havok-behavior-actions-ui**
  - Paste: `Operation::paste` when the clipboard is of the file that is shown, else `plan_paste` and `paste_snapshots`. Take the snapshots at Copy.
  - Dark Souls III: call `open_character_file` before an edit that can add animations, or they can't be listed.
  - Delete events and variables before the operations of the same step that add objects.
  - Plans of templates and registration hold places of the file that they were made for. Plan again after a change.
- **core-mcp-tools-scripts**: `BhvEdit::without_selecting()`, since the C# tools leave the selection alone.
- **sb-edit**: a group whose undo fails half way isn't put back exactly (the value that another view set meanwhile is lost). A call that marks or closes several documents with one
  announcement is missing: `bhv_backend/loading.rs` works around it, and `ed-param` has the same loop in `mark_unsaved`.

## Open

- Two files of a binder can get one name when a deletion is undone after another view gave the name away. Only the first is in the list then.
- `Draft` takes quadratic time for thousands of changes to one list in one step: 6000 replaced and 3000 removed elements take about one second.
OPEN_FINDINGS

## Traps

- **Reference data** comes from the real C# classes: `parity-app/Generators/Havok*.cs` (`tauri/README.md` says how to run them). Start them with `dotnet Smithbox.ParityApp.dll NAME`. A generator that
  needs `Res` wants that folder of the app beside its dll. `Path.GetFileName` splits only at `/` on Linux, so names with backslashes come out differently there than on Windows.
- **One text or two**: a tagfile has a text once when two fields hold the same instance (`Arc<str>` here, `string` in C#). A copy of a text in the wrong place changes the bytes of the file.
- **The C# reader** of tagfiles loses a pointer that closes a circle. `sb-havok` keeps it. Leave circles out of data that is compared.
- **Panics on other threads** close the program: the hook in `sb-core/src/app_host/crash.rs` only spares the thread of the command.
- **Random comparisons** found nearly all faults. The larger ones of the second readers are kept on the branch `claude/handover-check-tools`, in `havok-files`; they are not part of
  the repository. `x_doc_fuzz.rs` compares edits of several views with a simple model, `HavokBankCheck.cs` with `bank_check.rs` compares lists of commands in 12 games.

## Checks

The merged packages were each read by two agents that hadn't written them. On the branch, a second reader has gone through the first parts of
havok-behavior-core, and its findings are the last commit there. No record says that the rest was read.

## To verify by the maintainer

Nothing of this can be tried before havok-editor-ui (or havok-bhv-ui) is there. Then, on Windows with real files:

- Open, change and save a behavior file, a character file and a clip of each game, and see that the game loads them: everything in this stream rests on it.
- Binders with KRAK compression (Elden Ring, Sekiro, Armored Core VI) need the real Oodle library: they were never read or written.
- Split binders (`.hkxbhd` with `.hkxbdt`), loose `.hkx` files of Demon's Souls and Dark Souls, and binders with Shift-JIS names.
- The player's files of Elden Ring (`c0000`): the time that it takes to open, search in all files, compare with the game, and edit.
- Pasting from Elden Ring to Nightreign and back; templates and Register in Behavior on the game's own files.
- `/action/eventnameid.txt`, `variablenameid.txt` and `statenameid.txt` after a save with "Update name tables" on.
- Armored Core VI: about 98 `.behbnd` with 2068 `.bhv` files: load time, checks, and that the game accepts an edited one.
