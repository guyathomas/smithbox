# havok-editor-ui: the lists of the Havok Editor and the Behavior Editor

`ed-havok/src/editor_ui`, `ui/src/editors/hkx/ui` and `ui/src/editors/behavior/ui`: the categories, the binders, the files in one, the
files of all binders with behaviors, and the objects in a file. C#: `Editors/Havok Editor/GUI/{HavokEditorView,HavokCategoryView,
HavokBinderView,HavokFileView,HavokFileView_BehaviorList,HavokFileOutlineView}.cs` and `Framework/HavokCommandQueue.cs`. Reading, changing
and saving binders are in the [bank](../handover/havok-files.md).

## Where

- `views.rs`: `HavokViews`, what each view of both editors has chosen. `havok/view/info` is what every page asks for first.
- `show.rs`: a click, a link and an undo choose a binder and a file. Files are read in tasks, which a click in a list can't start: the view
  keeps what it `asked` for, and the page starts `havok/view/show` with it (`Reading` in `shared.svelte.ts`, once for each).
- `binders.rs`, `files.rs`, `behavior_files.rs`, `outline.rs`: the lists. The rows of files have the ids of the bank; the others get theirs
  from `rows.rs` for as long as the project is open.
- `changes.rs`: `havok/files/{copy,change,export}`. What is copied can be pasted in both editors.
- The behavior list has the names that `BehaviorFiles` knows so far. The page starts `havok/behavior-files/index` for the rest.
- `jumps` goes up when something else than a click chose the file. `follow.svelte.ts` scrolls the lists there, once.
- `Editor::show_step` of `sb-contract` is new: a single undo or redo first shows the file or the binder that it changes
  (`HavokEditorView.ShowActionTarget`). Editors whose views can show another file by then can use it too.
- `ui/src/editors/behavior` has only `panels.ts`: its pages are those of `hkx`, which look at the editor they are in.
- `havok/outline/selected` is the object that the Properties window shows. None stands for the whole file.

Links: `hkx/select/<category>/<binder>/<file>` and `behavior/select/<binder>/<file>`.

## Different on purpose

- The Contents window shows the outline at once. C# has a window "Categories" before it with "Outline" as its only entry.
- The root of the outline stands for the whole file. In C# a second click on the selected object does that.
- The outline has a search. The list of the eight categories has none.
- The tips of Paste, Delete, Rename and Insert say that Undo takes them back. Those of C# are from before that was so.
- What can't be done has a reason beside it in the menu, and a loose file offers nothing that needs a binder.
- A link to a collision that the type filter would hide sets the filter to all.
- A binder that can't be read says why in the list of its files, not only in the log.

## Left to others

- The Properties window: havok-properties-ui. The graph, states and events of a behavior: havok-behavior-views-ui. The state machines of
  Armored Core VI, which the Behavior Editor shows instead: havok-bhv-ui. `behavior/register/…`: havok-behavior-actions-ui.
- The tools of the Behavior Editor but the Character Reloader: havok-behavior-tools.

## To verify by hand

G71 in [PROGRESS](../PROGRESS.md). Also with real files: how long the list of behaviors takes to fill, and whether the outline of a large
collision or navmesh opens quickly.
