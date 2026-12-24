# core-event-flags: which event flags a game stores, and those of the running game

`sb-process/src/event_flags` and `ui/src/lib/event-flags`. C#: `Common/EventFlags`. Specification: map-core-2 §17.

## Where

- `allocation`: `EventFlagAllocation`, the four lists of Elden Ring (`event/eventflag/*.eventflagalloclist.dcx`) and what each range of IDs is
  for. `EventFlags::describe` and `warning` ask it.
- `layout`: where a flag is among the bytes of a game. `tables`: finds them in the game, for each of the three ways that games have
  (a tree, groups, a hash table). `monitor`: reads them, compares, keeps the history, and writes one.
- `EventFlags`, a part of every open project. `commands` and `rows`: what the page asks for.
- The warning beside a value: `EventFlags` is the `Resolver` of the aliases of event flags, so every property grid has it. The EMEVD Editor
  shows it beside an argument, and the range in the tooltips.

## Commands and lists

| Name | What it is |
|---|---|
| `event-flags/state`, `event-flags/poll` | The connection and what was read last. `poll` is a task that reads the game when its interval is over |
| `event-flags/options` | Pause and interval |
| `event-flags/{reset-baseline,clear-history,detach}` | As the buttons |
| `event-flags/write` | A task: changes one flag |
| `event-flags/flag` | Whether one is on and stored, and its range |
| `event-flags/found` | What to say above the list |
| `event-flags/flags` | List, with `{ view, filter }`. `rows.rs` names the cells. A row of two cells is a new start in the log |

No event says that a flag changed: that would come many times a second. The page polls while a tool is shown and compares `version`.

An editor registers the tool with its own searches:

```svelte
<EventFlagTool searches={[{ label: 'EVENTFLAG_Tool_Find_Params', go }]} click="toggle" />
```

The Param Editor has it. The EMEVD and the ESD Editor get it with their search tools.

## Different on purpose

- The lists are read on a thread when somebody first asks, and the warnings come once they are.
- The interval and the pause belong to the project, not to the program.
- A node of the game's tables that can't be right is skipped and counted, up to 10,000 nodes, so a table that is being changed can't
  hold the program.
- A flag can't be changed while another tool works with the game. It says so.
- On a system other than Windows the tool says that it isn't available.
- The warning is a short text with the reasons as its tooltip. C# has only a mark.
- The range of a flag stands beside its alias in the EMEVD Editor. C# shows only the range.

## Tests

`cargo test -p sb-process --test event_flags`, with stand-ins for the seven games; `cargo test -p ed-emevd --test flags`;
`pnpm vitest run src/lib/event-flags`. What is said of each ID and the places of the flags are compared with the C# program
(`parity-app/Generators/CoreEventFlags.cs`), with made-up lists. No real game was read.

## To check with a real game, without anti-cheat

- Elden Ring, Param Editor, Tools > Event Flags: "Watching" comes with the character. Open a door or rest: the flags appear with their names.
- Change a flag that opens something, and see it in the game. After loading another save the log has a new start.
- The same for each other game you have: the number of flags is above 0 and changes show.
- An event flag that Elden Ring doesn't store has a warning in the Param and in the EMEVD Editor. A flag of the game never has one.
