# Port: visual-material-core

The backend of the Material Editor: the materials of a project and its game, their edits, properties, checks and scans. The lists and tools of
the page are `visual-material-ui`.

## Where

Crate `ed-material`. C#: `Editors/Material Editor/{Actions,Data,Utils,Enums,JSON}` and the state in `Framework/`.

- `material`: one material without a project. `Material` (MTD or MATBIN), its entries, `Field` and `Change`, keys, names, checks, JSON, search,
  kinds, templates, and `ShaderInfo` (MaterialShaderInfo).
- `bank`: `MaterialBank`, a part of the project. Each binder is a document, each file in it has an id that stays when it is renamed, or deleted and
  back. `VanillaMaterials` has the game's. Loading and saving.
- `edit`: `EditMaterials`, the one action, which is a list of changes that each know their way back; and the views.
  Every material and entry has a number (`bank/entries.rs`), by which a step finds it again after steps of other views.
  What was removed or replaced waits in the bank, where steps of other views still change it, until it comes back.
- `props`: the two property providers. `scans`: which model uses a material, where textures are, small pictures. `analysis`: summary, checks,
  search with mass edit, JSON files, shader panel.

`MaterialBank::definition(name)` is `GetDefinition` for the renderer, `file_of(path)` the file that a model means.

## Commands

| Command | What it does |
|---|---|
| `material/binders`, `material/file` | The binders; all that the panels show around the properties of a file |
| `material/shader`, `material/file/json`, `material/entry/json` | The shader panel; what "Copy" puts on the clipboard |
| `material/views`, `material/view/state` | The open views; what one shows |
| `material/view/{open, close, activate, select-source, select-binder, select-file, search}` | Edits of the views, no undo steps |
| `material/file/{unique-name, name-problem}` | A name for a copy; what is wrong with a typed one |
| `material/file/{duplicate, rename, delete, revert, paste}` | Edits, one step each |
| `material/entry/{paste, revert, set-texture, fix-key}` | Edits of a param, sampler or texture |
| `material/entries/{restore, add-missing}` | Adds what the game's material has, or all others of the shader |
| `material/check` | Task: unsaved ones, a binder or all |
| `material/search`, `material/search/{edit-values, edit-paths}` | Task: finds materials or entries; edits of everything found |
| `material/file/{export, import}`, `material/export-modified`, `material/modified-count` | Tasks: JSON files; the count is a query |
| `material/usage`, `material/usage/{scan, of, model}` | How old the scan is; task; users of a material; materials of a model |
| `material/textures`, `material/textures/{scan, search, find}` | The same for textures |
| `material/textures/preview` | Task: a picture as `Bytes` |

The link `material/select/<path>` selects the file that a model with this path uses. A slash in the path is fine.

## For the interface package

- Take `ed-material/{edit,scans,analysis}.ts` from the bindings. What has `docs` changes with `doc-changed` of those; a view, a search text and a
  finished scan tell with `view-changed`. An edit of the views of a closed view is an error.
- Property grids: sources `material/parameters` and `material/textures`, the file id as the only object, and the view, whose search then
  filters the rows. **Groups start open**: `open` of `props/rows` has the paths that the user *closed*.
- `Custom` decorations of the rows, with the types in `props/rows.rs`: `material-entry` (`list`, `index`, `name`, `vanilla`: for the menu
  of an entry), `material-uses` (`text`, `all`), `material-fix-key` (show a button for `material/entry/fix-key` with the path of the row),
  `material-texture` (a texture name for `find` and `preview`), `material-type` (when the setting for the type column is on).
- Keys are read-only. They follow their text in the same step. Paste and `Insert` take an index; one behind the end is the end.
- The lists of binders and files are yours to add, as list providers in this crate that read `MaterialBank`, with the filters by kind
  (`MaterialKinds::of`), "Modified Only" (`VanillaMaterials::status`) and the marks for shared names (`binders_with_name`).
- `edit-values` and `edit-paths` work on the last search *of that view*. An entry that moved is found by its name, one that is gone is counted as
  skipped. Search again to show new values. Closing the view forgets the search.
- A picture is the width and height of the texture as two little-endian u32, and then a PNG of at most `size` pixels. An error stays until the
  call has `reload`. 48 pictures are kept, one container is read at a time.
- `Usage.json` and `Textures.json` in `.smithbox/Project/Material` are read with the materials. `isStale` is found out then.
- `MaterialPreview` isn't here: models in viewports are reloaded 350 ms after a `doc-changed` by whoever has the viewport.

## Saving

A changed binder is read again from the disk. Files that didn't change keep their bytes, all are numbered from 0, and the binder keeps its flags
and compression. A changed material with an error (`Param_Type_None`) stops its binder, and `SaveReport` says which material. "Allow Unmodified
Save" writes the selected material anew, not in automatic saves. Kraken is checked by unpacking it (`compress_for_save`).

A file is modified when it differs from the disk, not when it was touched: a change made back by hand is none.

Loading again reads once more when something was saved in the meantime, so that it never shows the state from before a save as the
one on the disk.

## Bugs of the C# that lose data, fixed here

- It looks for the bytes of an unchanged file by its name at the time of saving. After deleting A, renaming C to A, saving and undoing both, A gets
  C's bytes. Of two files with one name, both get the bytes of the first. Here a file knows its place in the binder.
- When the project's binder is gone, it starts from the game's and drops what the user saved before. Here all materials are written.
- It drops files that another program added to the binder. Here they stay, at the end.
- A renamed file loses the flags it had.

## Kept, or decided by chance in C#

- Params in the recipes' lists of texts (`DetailChannels`) are never named as used by the shader.
- Templates take the most common type and value. Between equally common ones C# takes any; here it is the first in load order. The names in the two
  scan files are sorted.

## Different on purpose

- A name that Windows can't have in a file is refused on import too. Files that can't be read can't be renamed or deleted.
- `definition` takes the exact name first and then one in other letters; `GetDefinition` only the exact one, unlike `file_of`.
- Loading is one step: the game's materials are there when the editor opens (C#: "loading…"). What is the same is in memory once.
- A picture is never enlarged. Without a container in the file lists there is no link to the Texture Viewer.
- Dragging a number steps by about a hundredth of the largest component. Lists can get an entry at any place, and every field can be reverted.
- JSON where a list has `null` is an error with a message (C#: an exception).
- Undoing the addition or replacement of an entry that another view has removed or replaced since is refused, with nothing
  changed, until that view brings it back. C# changes whatever is there.
- After steps of other views, an entry or a file can come back at another index, at most at the end.
- `ParamRef` of the files in `Assets/MATERIAL` isn't read: nothing shows it.

## Compared with C#

Generator: `parity-app/Generators/VisualMaterialCore.cs`.

- Materials without a project: bytes, signature, JSON, damaged JSON, checks, kinds, searches, value and path edits, templates, keys, names in FLVERs and
  TPFs, slots and uses for every shader of the tables. Besides the fixtures, three runs with other seeds: 21,000 texts as JSON, 33,000 damaged
  FLVERs, TPFs and BHDs, 9,000 searches, 10,000 missing entries. The only difference: C# reads a BHF4 whose hash table is said to be outside.
- Projects of DES, DS1, DS3, SDT, ER and AC6: what is loaded, every kind of edit with undo and redo, both scans, the unsaved list, and the saved
  binders byte for byte when unpacked.

## Speed

`cargo test --release -p ed-material --test speed -- --ignored --nocapture`: 10,000 MATBINs with 295,000 params and 105,000 samplers (55 MB) in the
game and, 100 of them changed, in the project. On four shared cores: loading 0.8 s and 160 MB, a save 0.9 to 1.5 s, the first edit 8 ms and the next ones
0.1 ms, a search 30 to 75 ms, a check of all 130 ms, one edit of 236,000 values 160 ms.

## To check with real files

- ER and AC6, whose binders have Kraken: load, change one material, save, start the game. The other materials should have the same bytes.
- DES (`mtd.mtdbnd` and `.dcx`) and DS1: the same with BND3, and PTDE's unpacked files.
- Both scans on a whole game: how long they take, and whether C# reads the files they leave.
- Pictures of textures in `.tpfbhd` of maps, of the PS3 and PS4 (DES, BB).
