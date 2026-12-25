# havok-node-graph: the graphs of state machines

The Graph windows of the Behavior Editor: `ui/src/editors/behavior/ui/Graph.svelte` for Havok behaviors (C#:
`HavokStateMachineGraphView.cs`) and `ui/src/editors/bhv/ui/Graph.svelte` for Armored Core VI (`BhvGraphWindow.cs`).

## Where

- `ui/src/lib/node-graph`: the widget. It gets nodes with places, links and ports in rem, draws what is in the window, and says what
  was clicked, opened and connected. It knows nothing of behaviors. A node says how large it is; nothing is measured.
- `ed-havok/src/behavior_core/graph.rs`: the links between the states, and the layout in columns and rows.
- `behavior_ui/graph.rs`: which state machine is shown and what is selected in it, for each view, and the fields of a link's transitions
  (`behavior/link`). `behavior/view/edited` is what the Properties window shows: what is selected in the graph, until something is
  selected in the Contents window, which goes on with its own `behavior/view/selected`.
- `bhv_ui/graph_layout.rs`, `bhv_ui/graph.rs`: the same for Armored Core VI, where the graph shares the selection of the other windows.

`tests/fixtures/graphs` has 150 layouts of the C# app (`parity-app/Generators/HavokGraphs.cs`).

## Different on purpose

- Up to 100 states and 300 links of a file of Armored Core VI are drawn. C# stops at 60 and 100, for its renderer.
- The wheel zooms. The arrow keys, Enter, + and - work, too.
- All nodes of a Havok behavior are equally large, and a long text is cut; the tip has it.
- A click on the background selects nothing, and the Properties window goes back to what the Contents window has.
- Turning on "Follow Selection" jumps at once. For an event or a variable the graph shows the state machine of the outline.
- An event without a name is `#` and its number.
- The event that is looked for can be matched exactly, with the box before the field.

## To verify by hand

G77 in [PROGRESS](../PROGRESS.md).
