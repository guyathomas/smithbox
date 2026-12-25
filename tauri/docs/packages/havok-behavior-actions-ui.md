# havok-behavior-actions-ui: what the menus of the Behavior Editor do to a behavior

`ed-havok/src/behavior_ui/actions` and `ui/src/editors/behavior/ui/{actions.svelte.ts,Form.svelte,Register.svelte}`: adding, copying,
pasting and deleting clips, selectors, state machines, states, transitions, events, variables and modifiers, bindings, and "Register in
Behavior". C#: `HavokBehaviorActionsView*.cs` and `HavokCommandQueue.Register`. What an operation does to the file is in `behavior_ops`.

## Where

- `mod.rs`: `act` makes one step of operations, and shows what it made: in the list that is open if that has it, else in the outline.
- `forms.rs`: the dialogs are made in Rust. A page sends which one it is (`BehaviorForm`) and what the user changed so far, and gets the lines
  and fields to show; `behavior/form/apply` gets the same. A field that wasn't changed isn't sent, so it follows the others: the name of the
  event is made of the name of the state. A new dialog needs a variant, a function that describes it and one that applies it, but nothing in
  the page. What each one shows is in `generators.rs`, `states.rs`, `variables.rs` and `clipboard.rs`.
- `direct.rs`: what needs no dialog (`behavior/do`), and what a menu has to know about an object (`behavior/actions`).
- `clipboard.rs`: the copies are kept for the whole program, as the objects of their file and as snapshots for other files.
- `registration.rs`: the link `behavior/register/<character>/<id>,<id>…` shows the behavior of the character and opens the dialog. What was
  asked for is a field of `HavokView`, so that it stays when another file of the binder is chosen in the dialog.
- `BehaviorSelected::picked` has the ids that all of these take. They are ids of places, not of rows.

## Different on purpose

- A field for a number can hold any text. What isn't a number is said below it, and can't be applied.
- Paste is always enabled, and says when nothing was copied: the page doesn't know what is in the clipboard of the program. The menu
  doesn't have the number of copies for the same reason.
- Duplicate and Delete of a modifier that is in no list say why they can't be done when they are chosen. C# disables them.
- "New Action" is always enabled in the menu; the dialog says why there is nothing to do.
- Unlink is in the menu of a row of "Used By", not a button before each. The binding of a variable has "Remove Binding" there, too.
- The options of a list have no copy of the menu of its selection.
- Another file in "Register in Behavior" keeps the ticks.

## Left to others

"Add Bookmark" in the menus: havok-behavior-tools. The scripts that name an event which is deleted: havok-behavior-scripts. Add Transition by
dragging in the graph, for which `AddTransition` already has both states: havok-node-graph.

## To verify by hand

G74 in [PROGRESS](../PROGRESS.md).
