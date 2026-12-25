# script-tae-ui-timeline: the events of the Time Act Editor

`ed-tae/src/ui/{graph,props}` and `ui/src/editors/tae/ui/{Graph,Properties}.svelte`: the events of an animation over time, and the properties of
the time act, the animation and the events that a view has selected. C#: `GUI/TimeActGraphWindow.cs`, `GUI/TimeActPropertiesWindow.cs`,
`Framework/TimeActEvent{Display,Filter,Groups}.cs`, `TimeActReverseLinks.cs`, `TimeActVanillaDisplay.cs`. The lists are in
[script-tae-ui-lists](script-tae-ui-lists.md), the actions in [script-tae-edit](script-tae-edit.md), the timeline in core-timeline.

## Where

- `tae_edit/tracks.rs`: which types of events are hidden, shown alone or collapsed. That holds for all animations of a view.
- `ui/graph/layout.rs`: which events are shown, also those of an imported animation, and their rows. `edits.rs`: dragging, new, copied and
  pasted events. Times are frames for the page and seconds in the files; a time within a thousandth of a frame is on it.
- `ui/props`: three providers for `core-props`: `tae/time-act`, `tae/animation` and `tae/event`. The objects of the last are the events that are edited
  together; the first one's values are shown. `parameters.rs` has the parameters of a layout with their decorations, `behavior.rs` the rows
  that a judge ID leads to, `raw.rs` the bytes of an event without a layout that fits. `info.rs` is what the panel shows around its grids.
- The page: `Graph.svelte` with `graph-menus.ts`, `AddEvent.svelte` and `player.svelte.ts`; `Properties.svelte` with `Links.svelte` (Imported By, Identical
  Events), `ForceLayout.svelte` and `Vanilla.svelte`, which draws the widget `tae/vanilla`.

## Commands

| Name | What it is |
|---|---|
| `tae/graph` | Rows, bars and all else that the graph shows. It changes with the view, the document and the settings |
| `tae/graph/event-types` | The types of events that can be added |
| `tae/graph/{pick,select-all}` | The selection |
| `tae/graph/tracks` | What the menu of a track does |
| `tae/graph/{drag,create,duplicate,copy,paste}` | Edits. What was copied goes into any animation of the project |
| `tae/properties` | What is selected, for the tabs, and why an event has no layout |
| `tae/properties/{imported-by,identical-events}` | Links. They need the whole source, so the page asks once a section is opened |
| `tae/properties/filter` | The search over the properties |

## Different on purpose

- The graph is below the properties over the whole width between the lists and the tools. The viewport will be beside the properties.
- While an event is dragged, the timeline moves it by itself. The properties change at the release, not during the drag.
- An event is dragged by its own frame: with a start at frame 3.4 it goes to 4.4. With Alt it isn't kept to whole frames. As C#.
- Values are typed into the fields and applied when the field is left. A refused one says why.
- The names of fields that the game no longer uses aren't dimmed; the help says so.
- The speed is a number, not a slider.

## Left to others

- The clock of the page only moves the playhead. The clip, its length, Auto Play, blending, the sounds and what the events do to the playback, with
  the texts "No animation clip" and "Event Speed", come with script-tae-playback. `usePlayer` is what it replaces.
- The rows of a judge ID for c0000 are those of the weapon that the viewport shows. Until there is one, they are those without a weapon.
- Mass Edit: [script-tae-massedit-ui](script-tae-massedit-ui.md).

## Tests

`cargo test -p ed-tae --test ui_timeline`, the unit tests of the modules above, `pnpm vitest run src/editors/tae/ui/timeline.test.ts` and
`e2e/script-tae-ui-timeline.spec.ts`. The files are those of script-tae-ui-lists. The layout and the colours were compared with C# only by reading.

## To check with real files

- c0000: animations with hundreds of events are drawn at once, and scrolling and zooming are smooth.
- The same animation in the C# program: the same rows in the same order, the same colours, and the same end of the playback.
- Events that last until the end of the animation, such as those of idle poses, end where the graph does and can't be dragged there.
- Fields that lead to params, effects, sounds and behaviors show their names, and a click goes there.
- An event is changed, saved, and seen in the game.
