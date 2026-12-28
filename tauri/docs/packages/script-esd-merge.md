# Talk, character and menu script merge

Before saving, the editor checks the names, IDs and contents of the scripts in the current
binder against the last successful load or save. An external addition, removal or edit
leaves both the project file and pending edits intact. The editor takes unrelated members
from the latest binder. Loose scripts use the bytes of the whole file for this check.

The ESD Editor's Merge tool reads another project, a mod folder, one script binder or a loose ESD. The File menu opens the same review directly. The engine in `ed-esd/src/merge` follows the C# editor's `Tools/Merge` code.

- The analysis includes unsaved scripts, reads unopened binders on the task thread and compares each ESD to its game copy. It prefers compressed files when both variants exist. Added and removed binder entries share the undo step with state changes. A separately confirmed file copy writes the source bytes immediately and registers the new container without unloading the other scripts.
- Both sides can add a submachine or state with the same number. The analysis finds free numbers and rewrites calls and transitions on the incoming side. A conflicting entry machine may take a user-specified ID when nothing in the script calls it. Taking an item also selects transitive dependencies, with warnings for missing dependencies.
- Merge inside states combines entry, exit and ongoing commands and descends through tests, pass commands and subconditions. Overlapping changes have individual choices. Cycles, ambiguous matches, excessive nesting and expensive comparisons leave a whole-state choice. A separate opt-in repair moves colliding talk-list slots and updates imported result tests.
- Apply checks the live objects again and validates the resolved state graph before committing. Stale edits are skipped, referenced objects are retained and an invalid combination rolls back the group. Full Mod Merge uses the same engine for loose or embedded ESD data, retaining omitted items and letting its caller resolve each conflict.

The tests in `crates/ed-esd/tests/merge.rs` cover script edits, binder changes, command merging, dependencies, stale edits, graph limits, menu slot repair and undo. The browser test in `ui/src/editors/esd/merge` covers file selection, options, renumbering and application. List merging and ID allocation received independent source review. The live C# application and actual game installations have not been exercised here.
