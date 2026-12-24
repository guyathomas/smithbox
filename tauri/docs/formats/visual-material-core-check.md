# Check: visual-material-core

What the agent that checked it reported.

## Found and fixed

- **Where:** src/edit/action.rs, src/bank/entries.rs **Problem:** A step held the index of its param, sampler or texture. After another view had added or removed an entry before it, undo and redo changed or removed another entry. Entries have numbers now, and a step finds its entry by them. What another view removed or replaced is changed where it waits to come back, as in C#, where a step holds the object. Without that, a step whose entry was gone for good would have blocked the history of its view.
- **Where:** src/bank/loading.rs, load **Problem:** When the user edited and saved while the materials were loaded again, the older contents were shown as those on the disk, and the next save wrote them over the saved edits. It reads again now when a save ran or runs. Before, a running save also made loading fail.
- **Where:** src/bank/mod.rs, insert **Problem:** A deleted file could not come back after another view had deleted others: its index was behind the end. It becomes the last one now.
- **Where:** src/bank/mod.rs, change **Problem:** A step for a file that another view had added, and taken back for good, failed every time, and with it every older step of its view. Files that were removed are kept in the bank and are changed there.
- **Where:** src/bank/binder.rs, saved **Problem:** A file that was deleted during a save counted as modified when it came back, though nothing was unsaved.
- **Where:** src/edit/views.rs, close **Problem:** A new view gets the number of a closed one and had its search results: "edit the values found" changed what the closed view had found.
- **Where:** src/analysis/search.rs, edit **Problem:** After entries had moved, a mass edit found each by its name. Of several with one name in a list the first was found every time, so the others kept their values and were counted as changed. Each is edited once now.
- **Where:** tests **Problem:** Changing the Rust on purpose showed what no test noticed: the steps of a closed view, an intensity below 0, the search in the floats of a texture, two sizes of one picture and the largest size, a texture path without an extension, a param that only looks like a colour. Each has a test now. tests/random.rs is new: edits, undo, redo, saves and edits during saves in three views, in an order made by chance (`SEEDS=40` for more).

## Found and left

- `cargo clippy -p ed-material --all-targets --locked -- -D warnings` stops at two warnings (needless parentheses) in crates/sb-texture/src/format.rs of this branch, which this check was to leave alone. With `--no-deps`, which looks at ed-material only, it passes.
- **ed-param has the same fault with loading** (crates/ed-param/src/bank/loading.rs, load): params that were edited and saved while they are loaded again are shown as before the save. Read, not tried, and outside this piece.
- Undoing the addition of an entry or file that another view removed since is refused until that view brings it back. If that view was closed, this can't happen any more, and the older steps of the first view can't be undone either.
- When two views change the same thing and undo in another order than they did it, undoing everything doesn't lead back to the beginning, and the file stays modified. As in C#.
- Of several files with one name in a binder, another program may have changed how many there are. Then a save can take the bytes of one for another.
- When the project's binder is gone, all materials are written, also those of the game. If one of those has an error (a param without a type), the save is refused.
- MTD texts with letters that Shift-JIS doesn't have get a `?` on saving, without a message. As in C#.
- A damaged TPF (up to 100,000 names) or FLVER (4096) whose names all point to one very long text can take very much memory in a scan. As in C#; the file has to be made for it.
- A few errors, such as "The material isn't there any more", are in English only.

## Checked and right

- Read beside the C#: loading, saving, all actions, JSON, vanilla materials, templates, checks, queries, kinds, keys, usage and texture scans, name readers, previews, transfer, search with mass edit, and the search above the properties.
- Saving: unchanged files keep their bytes, also with the same names, after renames, deletions, a failed save, undo across saves, and changes by another program. Demon's Souls gets both of its files. 40 random runs of 250 steps each, half of them edits, a fifth saves: what counts as unmodified is always what the disk has, a save writes what was shown when it began, and every history can be undone to its end.
- Every edit command calls `take_back` before it builds its step.
- JSON files with unknown keys, null, doubled keys and numbers written in other ways are read as C# reads them, or refused with a message where C# throws.
- 24 single changes of the code, most of the fixes undone among them, each with the tests of its part. 21 make a test fail; the other three are under "Not verified". 13 of them were tried before the last fixes were in.

## Not verified

- No real game file was available, and nothing was tried on Windows or in the application. What to try is in visual-material-core.md, "To check with real files".
- The C# was not run for this check: the comparison is by reading and by the fixtures that its generator had made. The generator was not run again.
- Not read in detail: the C# panels of the page (the rows' widgets and drag speeds, the shader panel, the links to textures), of which only what the fixtures cover was compared.
- Damaged files: the readers were read for loops, allocations and depth, and not run on random files beyond what the tests have.
- Changes of the code that no test notices and that have no test now: files that two lists of a scan have in common (`sources.retain` in scans/textures.rs), the mark of a colour's intensity that differs from the game's, and a name like `snp__color_3` (props/rows.rs).
- The speed after the fixes was not measured again.
