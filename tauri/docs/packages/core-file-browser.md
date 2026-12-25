# core-file-browser: every file of the game and the project

The File Browser: which files there are, what is in the binders and textures among them, and tools to find, export and unpack them. It
changes no file of an editor, so it has nothing to save or undo. C#: `Editors/File Browser`.

## Where

- `sb-project`: `FileSystem::stored` says where a file is stored, how large it is and in which order an archive has it.
- `ed-files`: the lists `file/tree`, `file/entries` and `file/textures`, and the commands. `lib.rs` says which file has what.
- `ui/src/editors/file`: the lists and the item in `ui/`, Find in Binders, File Exporter and File Unpacker in `tools/`.

Links: `file/select/<path>`. The slashes of the path stay as they are, and a path that ends with one is a folder. The Model Editor has
such a link in the menu of a model.

## What to know

- The tree is made once and shared by the views. A path keeps its id when the tree is made again. `file/update` looks at the project's
  folder and makes a new tree only when files came or went; the page runs it each time the editor is shown.
- An entry is known by its place in the binder, not by its name: some binders have two with the same name. Its key (`inner.bnd|a.flver`) is
  for links and the search.
- Archives pad files to 16 bytes. `container::read_exact` gives a file without that.
- `file/view/read` reads the shown file in a task and `file/preview` reads what is selected again, so no binder stays in memory.
- The unpacker writes a list, `.smithbox_unpack_manifest.txt`, which C# reads too. It only deletes files of that list, and refuses paths that
  lead out of the folder. A file that can't be noted there doesn't stay.
- The bookmarks are in `.smithbox/FileBrowserBookmarks.txt` of the project, as in C#.

## Different on purpose

- A file that is in several archives is listed once, and it is the one with full detail.
- Two entries with the same name are both there, and the second gets a number when they are exported. C# shows and exports the first twice.
- Without a selected entry the textures of all TPFs in the file are listed.
- Shift selects a range across folders. Folders in the range don't count.
- A file that only the project had leaves the list when it is gone, without a restart. The list looks for that whenever the editor is shown.
- The menus don't offer an editor that the project doesn't have.
- Exports, the search and reading a large binder can be stopped. How an export went is under the item, with each file that failed.
- What is wrong with a file is shown in the page and not only in the log.
- The menu of a row exports that file. C# exports the one that is shown, which is another one when several are selected.
- A file from an archive is previewed, copied and exported without the zeros that the archive has after it.
- Of the shell: the box of the docks can't be scrolled any more (`EditorHost.svelte`). Bringing a row into view could shift the whole editor up.

## Tests

`cargo test -p ed-files`, `pnpm vitest run src/editors/file` and `e2e/core-file-browser.spec.ts`. The project of the tests is one of Armored Core VI,
whose archives need no key. Nothing was compared with the running C# program, and no archive of a real game was opened.

## To verify by hand

G82 in [the list](../PROGRESS/to-verify.md).
