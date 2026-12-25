# havok-behavior-views-ui: what the Behavior Editor shows of a behavior

`ed-havok/src/behavior_ui` and `ui/src/editors/behavior/ui`: the outline of a behavior, the lists of its state machines, selectors, clips,
modifiers, variables and events, the table of its animations, and what uses the one that is selected. C#: `Editors/Havok Editor/GUI/Behavior
View` without the actions, the graph and the scripts. The questions about a file are answered by `behavior_core`.

## Where

- `mod.rs`: `Shown` is the behavior of a view: its document, its symbols and what is selected. `Shown::of` gives none for a file without
  an `hkbBehaviorGraph`; the page shows the tree of all objects then, as in the Havok Editor.
- `state.rs`: `BehaviorState` is a field of `HavokView`, and is new for each file. What is selected is kept as a place with the moment it was
  there, so that it is found again after other steps. `navigate` shows a node of the outline and opens the tree down to it; every link, use
  and undo goes through it or through `show_in`.
- `outline.rs`, `objects.rs`, `names.rs` and `uses.rs` are the lists `behavior/outline`, `behavior/objects`, `behavior/names` and
  `behavior/uses`. Selecting a row of the last one navigates.
- `info.rs`: `behavior/view/info` is for the Contents window, `behavior/view/selected` for the path and the uses in the Properties window.
- `properties.rs`: the source `behavior/name` has the properties of an event or a variable. Its rows for `hkbEventInfo` and the like are those
  of `havok/object`, with `info.`, `bounds.` or `value.` before their paths.
- Links: `behavior/event/<index>` and `behavior/variable/<index>`, for the file that is shown.

## Different on purpose

- "All Objects" is one more category: C# has no way to the root of a behavior file, nor to what the outline leaves out.
- The search is shared by the lists, as in C#, but ends when a link or "Show in Outline" selects something: it could hide it.
- Back, Forward and the switch for modifiers are buttons, too. C# has them only in the menu.
- The path over the properties has the nodes above the object, without the object.
- The bindings and the number of an event in the Properties window have a link to the variable or the event.
- Several events or variables can be selected; only the last one is edited.

## Left to others

Unlink, deleting transitions, "Set to None" and all other changes: [havok-behavior-actions-ui](havok-behavior-actions-ui.md). The graph:
[havok-node-graph](havok-node-graph.md). The filters and marks for events that a script names: havok-behavior-scripts.

## To verify by hand

G73 in [PROGRESS](../PROGRESS.md).
