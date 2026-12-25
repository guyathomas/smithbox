# havok-properties-ui: the Properties window of the Havok Editor and the Behavior Editor

`ed-havok/src/properties_ui` and `ui/src/editors/hkx/ui/{Properties,Type,Name,Index,FreeId}.svelte`: the fields of the object that is
selected in the Contents window, or of the whole file, and what the numbers in a behavior stand for. C#: `Editors/Havok Editor/GUI/
HavokPropertyView.cs`, `Framework/HavokPropertyDecorators.cs` and `HavokPropertyCache.cs`.

## Where

- The source is `havok/object`. A target has one id: an object's of its document, or one of `parts.rs` for a record that is stored in another
  object, such as a transition. That one stays right when entries before it are added or removed. A view that shows such records takes its
  id from `HavokViews.parts`.
- `rows.rs` makes the rows, `values.rs` reads and writes one value, `paths.rs` has the paths: `m_states[2].m_name`. A long list has parts of
  a hundred entries, whose paths end in `[100-199]`.
- `behavior.rs` adds what C# has in `HavokPropertyDecorators`: events, variables, states and character properties by name, the variable that
  a field is bound to, the animation of a clip and whether it exists, and the next free number of a clip.
- `edits.rs` makes the steps for undo. `search.rs` finds fields by name, and values after `val:`.
- `info.rs`: `havok/properties/info` is what the page asks first. When it names a file as `unread`, the page starts
  `havok/properties/load`: the game's copy, for the colours of what differs, and the animations of the character.
- The components `havok/type`, `havok/name`, `havok/index` and `havok/free-id` are defined in `hkx/ui/panels.ts`, for both editors.

## Different on purpose

- The list to pick an event or a state is beside its field, not in a row of its own.
- A list that leads to objects can't be put back to the game's with one click: its objects are in another file. Its fields can.
- Raw data that is hidden also hides lists of objects with raw data. C# still shows those lists.
- A cycle isn't opened by itself, nor more than some thousand rows. C# has no such limit.
- The column for the type has the type of the field. C# has the class of the object, for every field of it.
- An entry for a list of an abstract class needs a first entry to take the class from, as in C#. The refusal says so.

## Left to others

"Show in Events" and the jump to a variable, and the callback of a script: havok-behavior-views-ui and havok-behavior-scripts.

## To verify by hand

G71 in [PROGRESS](../PROGRESS.md). Also with real files: how a behavior of c0000 opens with "Open Trees Automatically", and whether the
animations that are said to be missing are really missing.
