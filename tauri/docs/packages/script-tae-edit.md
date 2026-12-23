# script-tae-edit

`ed-tae/src/tae_edit`: everything that the Time Act Editor does to time acts, without its windows: the actions, the views with their
selection and history, search, mass edit, links, and the fixes before a save. Read [script-tae-data](script-tae-data.md) first: it has the
words. Specification: map-script §1, §5, §11 and map-script-2 §12, §13.

## What it exports

```rust
history(view) -> HistoryId                           // each view has its own, which stays when it shows another source
TimeActViews                                         // a Part. get(view)? -> TimeActView { source, entry, animation, events, event_filter }
TimeActViews::open, close, activate, select_source, select_time_act, select_animation, select_events, set_event_filter
read(&TaskContext, view)                             // reads what the view shows, and follows the links that wait
search(..), show(..), TimeActFinds::get(project, view, Finder::{Local, Global, MassEdit}) -> Option<&Find>
mass_edit::{find, plan, apply, delete, MassEditFilter, MassEdit, Step, ..}
event_label, event_name, value_text, same_value, numbers::*, TimeMap

// actions. `new` gives None or an error when there is nothing to do; run them with project.execute(history(view), action)
EditTimeAct, RenameTimeAct, DeleteTimeAct, AddTimeAct, ReplaceTimeAct, RevertTimeAct, ImportAnimationFile
EditAnimations, AddAnimations(AnimationPlace::{ById, At(index)}), DeleteAnimations, ReorderAnimations, RevertAnimation, restore_removed
EditEvents::{times, unk04, parameter, bytes, force_layout, revert, new}, AddEvents, DeleteEvents, GroupEvents, revert_events
```

An action holds ids. What it takes out stays with its source, so that another view's history can still change it. Every action keeps the
values from before its **first** apply and puts those back, not what it finds when it is undone.

**Selection.** The first apply never moves the view, and selects something new only when the view shows what it belongs to. An undo or a
redo goes to what it changed, when that is of one time act. `actions/mod.rs` has `revealing`, `revealing_again` and `revealing_new` for this;
use them in new actions.

**Several actions as one step:** `sb_edit::Compound`. It undoes the last action first ([undo-order.md](../undo-order.md)).

## Commands

- `tae/views`, `tae/view/state`; `tae/view/open`, `close`, `activate`, `select-source`, `select-time-act`, `select-animation`,
  `select-events`, `filter-events`; task `tae/view/read`. **While `isWaiting` is true, call `tae/view/read`**: selecting a source doesn't read it.
- `tae/time-act/set`, `rename`, `delete`, `revert`, `sort-animations`, `restore-animations`; `tae/animation/set`, `delete`, `revert`,
  `group-events`; `tae/event/delete`, `revert`, `force-layout`; `tae/save-check`, `tae/save-check/fix`.
- Tasks `tae/search` and `tae/found/show`, list `tae/found`, `tae/found/state`, `tae/found/clear`. `isStale`: the view shows another source.
- Tasks `tae/mass-edit/find`, `plan`, `apply`, `delete`, list `tae/mass-edit/plan`, `tae/mass-edit/skips` and the queries for its forms.
  A plan changes nothing. What was changed or deleted since the find is left out and counted as `stale`. Skips come in at most 200 groups; a
  last group with an empty reason has the rest.
- Links: `tae/select`, `retime`, `retimemap`, `addevent`, `copyanim`; `navigate.rs` lists their parts.

Rows of `tae/found` are given by an id that no later find uses again, not by their position.

## What differs from C#

- Search shows and compares the bytes of a byte array, where C# compares the text "System.Byte[]".
- Undoing a change of an ID also puts the time act or animation back in its old place in the list.
- Restoring several deleted animations, undoing it and doing it again keeps their order. C# mixes it up, and saves it that way.
- Undoing a sort leaves the animations that were added since.
- When another view has changed the type of an animation's header since, undoing or redoing an edit of the header is an error that changes
  nothing. In C# the edit goes to the old header, which nothing shows.
- A mass edit refuses times and byte counts that the file can't store.
- A link that can't be followed gives an error and leaves the view as it was. C# writes some of them to the log and ignores others.
- Delaying the load of a new animation isn't offered for Demon's Souls, whose files have no such flag.
- The time act of a behbnd (Armored Core VI) can't be renamed, deleted or replaced, and no other added, by the backend too, not only by the page.

## Tests

- `steps_are_as_in_csharp` replays `tests/fixtures/tae_edit/<game>.json`: about 950 searches, plans, edits, undos and links in six games, one
  after another, with what C# finds and the hash of each time act. `parity-app/Generators/ScriptTaeEdit.cs` makes them from the projects of
  `tae_data`, so run `ScriptTaeData` first when those change. HANDOVER.md has how to build `parity-app` once and run one generator in seconds.
- The other tests are written by hand. `World` (`tests/common`) is a project on disk with a host; `world.check(action)` applies, undoes and does
  again. It needs the view to show the object already, because `assert_undo` wants the same reveal from the apply and the redo.
- Inside `world.act(|project| ..)` don't call `world.animation(..)` and the like: that takes a lock twice, which is an error.
- `UPDATE_BINDINGS=1 cargo test -p ed-tae` writes `ui/src/bindings/ed-tae/tae_edit.ts`.

**Gaps**, found by the agents that checked the package. No fault is known behind them:

- No mass edit in a fixture or test touches a parameter of the types u16, u32, s64, f32grad or aob: the generator picks the first event types
  with parameters, and those have none. Add one event type for each to `Layouts` in `ScriptTaeEdit.cs`.
- In the fixtures all sources are open, and nothing changes between a find and its apply. Changes in between, animations with the same ID and
  unopened sources are tested only in Rust, from reading the C#.
- The replay brings the parameters of every event to the length of its layout before it compares them, because C# cuts the padding. An edit that
  changed the padding wouldn't be seen there. It also doesn't compare the state after an undo; the tests by hand do.

## Left to the others

- **script-tae-ui-lists:** there are no lists of sources, time acts and animations for the page yet, and no commands for new, copied, pasted,
  imported and exported time acts and animations. The actions and `tae_data` (`CopiedAnimation`, `MovedFiles`, `prepare_files`, `free_category`,
  `check_name`) are there. A new time act or animation and its imported file are one `Compound`, with the import first.
- **script-tae-ui-timeline:** the lists of events, new and pasted events, dragging and event properties. The types of the timeline are in
  `sb_contract::timeline`. A drag is one step; its rules are in the comments there. `EditEvents::times` takes seconds, the timeline gives frames.
- **script-tae-massedit-ui:** all commands are there; it is only the window.
- **core-mcp-tools-scripts:** the commands and actions above are what its tools for time acts call.

## For the maintainer to check

No real game file was used. These need the editor's window (script-tae-ui-lists):

1. Delete and change events of a real character, undo all of it, save, and compare the time act with the game's: nothing is marked as changed.
2. Search all sources of Elden Ring for an event type, and see how long it takes.
3. Mass edit a parameter over a whole character, save, and see the change in the game.
